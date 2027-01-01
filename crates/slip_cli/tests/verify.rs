//! `spec/exec.md` §8.7 to §8.9 and `spec/verify.md` §5, §7 and §7.1
//! through the built executable: `slip verify`, `slip declare` and
//! `slip units` over trees and compilation databases the tests write.
//!
//! Every verdict is asserted from the report file and the exit status
//! both, never from the text alone; "this run's shard" from the run
//! record (`spec/verify.md` §7). Each test has its own directory and
//! store, under the work root (`common::work_root()`), removed on drop. Every wait on a
//! child is bounded.
//!
//! Sources are self-contained (no system header) and use only constructs
//! the walk digests today (`docs/wp/WP-052.md` Handback: plain functions,
//! structs, namespaces, calls, overloads, enums), except where a test is
//! about an indeterminate unit.

#[path = "../../../tests/common/built.rs"]
mod built;
mod common;
#[path = "verify/completed_class.rs"]
mod completed_class;
#[path = "common/every_cause.rs"]
mod every_cause;
#[path = "verify/failed_lookup.rs"]
mod failed_lookup;
#[path = "common/failed_lookup.rs"]
mod failed_lookup_programs;
#[path = "verify/injected_friend.rs"]
mod injected_friend;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;
#[cfg(target_os = "linux")]
#[path = "verify/wp483_environment.rs"]
mod wp483_environment;

#[path = "verify/visit_built_root.rs"]
mod visit_built_root;
#[path = "verify/wp268_attributes.rs"]
mod wp268_attributes;
#[path = "verify/wp268_neighbours.rs"]
mod wp268_neighbours;
#[path = "verify/wp280_closure_swap.rs"]
mod wp280_closure_swap;
#[path = "verify/wp291_member_pointer.rs"]
mod wp291_member_pointer;

#[path = "verify/wp313_nttp_type.rs"]
mod wp313_nttp_type;

#[path = "verify/wp315_member_qualifier.rs"]
mod wp315_member_qualifier;
#[path = "verify/wp327_namespace_operands.rs"]
mod wp327_namespace_operands;
#[path = "verify/wp336_conversion_name.rs"]
mod wp336_conversion_name;
#[path = "verify/wp383_explicit_instantiation.rs"]
mod wp383_explicit_instantiation;
#[path = "verify/wp383_review_variants.rs"]
mod wp383_review_variants;
#[path = "verify/wp467_conversion_denoted.rs"]
mod wp467_conversion_denoted;

#[path = "verify/wp420_closed_world.rs"]
mod wp420_closed_world;

#[path = "verify/wp325_destructor.rs"]
mod wp325_destructor;

#[path = "verify/wp398_adl_bringer.rs"]
mod wp398_adl_bringer;

#[path = "verify/using_enum.rs"]
mod using_enum;
#[path = "verify/wp287_traced.rs"]
mod wp287_traced;
#[path = "verify/wp475_content.rs"]
mod wp475_content;
#[path = "verify/wp475_determinate.rs"]
mod wp475_determinate;
#[path = "verify/wp484_prototypes.rs"]
mod wp484_prototypes;
#[path = "verify/wp504_ctor_errors.rs"]
mod wp504_ctor_errors;
#[path = "verify/wp512_created.rs"]
mod wp512_created;
#[path = "verify/wp557_import_evidence.rs"]
mod wp557_import_evidence;
#[path = "verify/wp567_member_qualifier.rs"]
mod wp567_member_qualifier;
#[path = "verify/wp611_older_store.rs"]
mod wp611_older_store;
#[path = "verify/wp623_image.rs"]
mod wp623_image;
#[path = "verify/wp630_failed_attempts.rs"]
mod wp630_failed_attempts;
#[path = "verify/wp652_placed_class.rs"]
mod wp652_placed_class;
#[path = "verify/wp734_attribute_tag.rs"]
mod wp734_attribute_tag;

use std::collections::BTreeMap;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use slip_cli::image::Image;
use slip_exec::store::{Access, Store};
use slip_exec::worker::PostImage;
use slip_model::declared::Declared;
use slip_model::formats::content_id;
use slip_model::json::{self, Value};
use slip_model::transform::Ownership;
use slip_model::verdict::{FindingKind, VerdictKind};
use slip_model::{Digest, Plan, RunRecord, Shard, Status};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");

/// The bound on one `slip` command.
const BOUND: Duration = Duration::from_mins(3);

/// A subject tree `s/`, a post tree `post/`, a compilation database over
/// `s/` and a store, in a directory of their own.
struct Fixture {
    root: case_scratch::Scratch,
}

/// What a finished `slip` did.
#[derive(Debug)]
struct Out {
    status: ExitStatus,
    stdout: String,
    stderr: String,
}

impl Out {
    fn code(&self) -> Option<i32> {
        self.status.code()
    }

    /// The value of the stdout line `<key> <value>`.
    fn value(&self, key: &str) -> Option<&str> {
        self.stdout.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
    }

    fn last_line(&self) -> &str {
        self.stdout.lines().last().unwrap_or("")
    }

    fn stderr_lines(&self) -> Vec<&str> {
        self.stderr.lines().collect()
    }
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        Self::new_in(Self::scratch(name))
    }

    fn scratch(name: &str) -> case_scratch::Scratch {
        case_scratch::Scratch::from_root(common::work_root, &format!("wp053-{name}")).unwrap()
    }

    fn folding_scratch(name: &str) -> case_scratch::Scratch {
        case_scratch::Scratch::from_root(common::folding_root, &format!("wp053-{name}")).unwrap()
    }

    fn new_folding(name: &str) -> Self {
        Self::new_in(Self::folding_scratch(name))
    }

    fn new_in(scratch: case_scratch::Scratch) -> Fixture {
        let root = scratch.canonicalized().unwrap();
        std::fs::create_dir_all(root.join("s")).unwrap();
        std::fs::create_dir_all(root.join("post")).unwrap();
        Fixture { root }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn text(p: &Path) -> String {
        p.to_str().unwrap().to_owned()
    }

    fn write(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }

    /// `rel` in both trees.
    fn both(&self, rel: &str, text: &str) {
        self.write(&format!("s/{rel}"), text);
        self.write(&format!("post/{rel}"), text);
    }

    /// `cdb.json`: one entry per file of `s/`, compiled from `s/`.
    fn db(&self, files: &[&str]) {
        self.db_std(files, "c++17");
    }

    fn db_std(&self, files: &[&str], standard: &str) {
        let dir = Fixture::text(&self.path("s"));
        let items: Vec<String> = files
            .iter()
            .map(|f| {
                format!(
                    "{{\"directory\": \"{dir}\", \"file\": \"{f}\", \"command\": \"clang++ \
                     -std={standard} -c {f}\"}}"
                )
            })
            .collect();
        self.write("cdb.json", &format!("[\n{}\n]\n", items.join(",\n")));
    }

    fn slip(&self, args: &[&str]) -> Out {
        let mut cmd = proc::program(SLIP);
        cmd.args(args).current_dir(&self.root);
        run_bounded(cmd)
    }

    /// `slip parse --db cdb.json` and the plan's id; `extra` are more options.
    fn parse_with(&self, extra: &[&str]) -> String {
        let mut args = vec!["parse", "--db", "cdb.json", "--store", "store", "-j", "2"];
        args.extend(extra);
        let out = self.slip(&args);
        assert!(matches!(out.code(), Some(0 | 1)), "{out:?}");
        out.value("plan").expect("a plan line").to_owned()
    }

    fn parse(&self) -> String {
        self.parse_with(&[])
    }

    /// `slip verify --plan <plan> --store store -j 2 <extra>`.
    fn verify(&self, plan: &str, extra: &[&str]) -> Out {
        let mut args = vec!["verify", "--plan", plan, "--store", "store", "-j", "2"];
        args.extend(extra);
        self.slip(&args)
    }

    /// `verify` with `--report report.json` and the report read back.
    fn verify_report(&self, plan: &str, extra: &[&str]) -> (Out, Value) {
        let mut args = extra.to_vec();
        args.extend(["--report", "report.json"]);
        let out = self.verify(plan, &args);
        let report = json::parse(&std::fs::read(self.path("report.json")).unwrap())
            .unwrap_or_else(|e| panic!("the report is JSON: {e}\n{out:?}"));
        // WP-341: every cause of each indeterminate finding is pinned.
        let case = every_cause::case_of(&self.root);
        if let Err(e) = every_cause::check("verify", &case, &report) {
            panic!("{e}\n{out:?}");
        }
        (out, report)
    }

    fn plan(&self, id: &str) -> Plan {
        let bytes = std::fs::read(self.path("store/plans").join(format!("{id}.plan"))).unwrap();
        Plan::from_bytes(&bytes).unwrap()
    }

    /// The observer ids of the plan, in plan order, with their main files.
    fn observers(&self, plan: &str) -> Vec<(Digest, String)> {
        self.plan(plan)
            .observers
            .iter()
            .map(|o| (o.id, String::from_utf8(o.main.path.clone()).unwrap()))
            .collect()
    }

    fn shard_path(&self, plan: &str, phase: &str, round: u64, observer: &Digest) -> PathBuf {
        self.path("store/shards")
            .join(plan)
            .join(format!("{phase}.{round}"))
            .join(format!("{observer}.shard"))
    }

    fn shard(&self, plan: &str, phase: &str, round: u64, observer: &Digest) -> (Shard, Digest) {
        let path = self.shard_path(plan, phase, round, observer);
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        (Shard::from_bytes(&bytes).unwrap(), content_id(&bytes).unwrap())
    }

    /// The run record a `verify` or `parse` printed (`run <path>`).
    fn run_record(out: &Out) -> RunRecord {
        let path = out.value("run").expect("a run line");
        RunRecord::from_bytes(&std::fs::read(path).unwrap()).unwrap()
    }

    /// The run records of phase `verify` in the store.
    fn verify_runs(&self, plan: &str) -> usize {
        std::fs::read_dir(self.path("store/runs").join(plan)).map_or(0, |d| {
            d.filter(|e| e.as_ref().unwrap().file_name().to_str().unwrap().starts_with("verify."))
                .count()
        })
    }
}

fn run_bounded(mut cmd: Command) -> Out {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("start slip");
    let stdout = reader(child.stdout.take().unwrap());
    let stderr = reader(child.stderr.take().unwrap());
    let status = wait_bounded(&mut child);
    Out { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() }
}

fn reader(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = r.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

fn wait_bounded(child: &mut Child) -> ExitStatus {
    let deadline = Instant::now() + BOUND;
    let mut pause = Duration::from_millis(1);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("slip did not finish within {BOUND:?}");
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(25));
    }
}

// ----- reading the report -------------------------------------------------------

fn get<'v>(v: &'v Value, path: &str) -> &'v Value {
    path.split('.').fold(v, |v, k| v.get(k).unwrap_or_else(|| panic!("no `{path}` in the report")))
}

fn str_at<'v>(v: &'v Value, path: &str) -> &'v str {
    get(v, path).as_str().unwrap_or_else(|| panic!("`{path}` is not a string"))
}

fn u64_at(v: &Value, path: &str) -> u64 {
    get(v, path).as_u64().unwrap_or_else(|| panic!("`{path}` is not a number"))
}

/// The run's one observer is accepted by outcome.
fn by_outcome(report: &Value) -> bool {
    assert_eq!(u64_at(report, "observers.selected"), 1);
    u64_at(report, "observers.verified_by_outcome") == 1
}

/// The seven state counts of `observers`, in the order of `spec/verify.md`
/// §7's table.
fn states(report: &Value) -> [u64; 7] {
    let names = [
        "verified",
        "unchanged",
        "mismatch",
        "not_parsed",
        "unverifiable",
        "never_parsed",
        "failed",
    ];
    names.map(|n| u64_at(report, &format!("observers.{n}")))
}

fn groups(report: &Value) -> Vec<(String, String)> {
    get(report, "findings.groups")
        .as_array()
        .unwrap()
        .iter()
        .map(|g| (str_at(g, "kind").to_owned(), str_at(g, "name").to_owned()))
        .collect()
}

/// The verdict is the report's and the exit status agrees with it
/// (`spec/exec.md` §8.7): 0 verified, 1 not verified, 4 incomplete; the
/// text's last line says the same.
fn assert_verdict(out: &Out, report: &Value, verdict: &str) {
    assert_eq!(str_at(report, "verdict"), verdict, "{out:?}");
    let (code, line) = match verdict {
        "verified" => (0, "verdict verified"),
        "not_verified" => (1, "verdict not verified"),
        "incomplete" => (4, "verdict incomplete"),
        other => panic!("no verdict {other}"),
    };
    assert_eq!(out.code(), Some(code), "{out:?}");
    assert_eq!(out.last_line(), line, "{out:?}");
}

fn counter(shard: &Shard, name: &str) -> Option<u64> {
    shard.counters.iter().find(|c| c.name == name).map(|c| c.value)
}

/// A finding that is a fact about the program, not about what the walk
/// could not digest.
fn real(k: FindingKind) -> bool {
    !matches!(k, FindingKind::Indeterminate | FindingKind::DerivedIndeterminate)
}

// ----- the trees ---------------------------------------------------------------

const HEADER: &str = "#pragma once\n\
namespace old {\n\
struct S { int v; };\n\
int g(S *s);\n\
enum E { e1, e2 };\n\
}\n\
int h(int);\n\
int h(char);\n";

const U0: &str = "#include \"a.h\"\nint f0(old::S *s) { return old::g(s) + h(1); }\n";
const U1: &str = "#include \"a.h\"\nint f1() { return h(2) + old::e2; }\n";

/// Two observers over a shared header, the same in both trees.
fn two_units(name: &str) -> Fixture {
    two_units_in(Fixture::scratch(name))
}

/// [`two_units`] using the supplied scratch.
fn two_units_in(scratch: case_scratch::Scratch) -> Fixture {
    let f = Fixture::new_in(scratch);
    f.both("a.h", HEADER);
    f.both("u0.cpp", U0);
    f.both("u1.cpp", U1);
    f.db(&["u0.cpp", "u1.cpp"]);
    f
}

/// The post tree with `old` relocated to `fresh` (every spelling).
fn relocate_in_post(f: &Fixture) {
    f.write("post/a.h", &HEADER.replace("namespace old", "namespace fresh"));
    f.write("post/u0.cpp", &U0.replace("old::", "fresh::"));
    f.write("post/u1.cpp", &U1.replace("old::", "fresh::"));
}

fn image<'a>(f: &'a Fixture, s: &'a mut Vec<String>) -> Vec<&'a str> {
    s.clear();
    s.push(Fixture::text(&f.path("s")));
    s.push(Fixture::text(&f.path("post")));
    vec!["--root", &s[0], "--post", &s[1]]
}

// ----- verify: states, verdicts and statuses ---------------------------------------

// spec/verify.md §7, §7.1; spec/exec.md §8.7: the identity, nothing
// declared: every observer verified at the sums with one parse
// (`verify.reparsed` 0); status 0; nothing on standard error; the post
// of every job as a worker sees it: `pre` 0 (the verdict compares
// against the map shard of round 0, its content id) and the declared
// changes the command published (the rules' id of the run).
#[test]
fn s7_identity_verified_one_parse_each() {
    let f = two_units("identity");
    let plan = f.parse();
    let (out, report) = f.verify_report(&plan, &[]);
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [2, 0, 0, 0, 0, 0, 0]);
    assert_eq!((u64_at(&report, "observers.plan"), u64_at(&report, "observers.selected")), (2, 2));
    assert_eq!(out.stderr, "");
    assert_eq!(out.value("selected"), Some("2 of 2"));
    assert_eq!(out.value("image"), Some("identity"));
    let none = Declared::none();
    assert_eq!(str_at(&report, "declared"), content_id(&none.to_bytes()).unwrap().to_string());
    assert_eq!(str_at(&report, "rules"), none.rules().id().to_string());
    let record = Fixture::run_record(&out);
    for (o, _) in f.observers(&plan) {
        let (shard, id) = f.shard(&plan, "verify", 0, &o);
        let (_, map_id) = f.shard(&plan, "map", 0, &o);
        let v = shard.verdict.as_ref().unwrap();
        assert_eq!(v.kind, VerdictKind::Verified);
        assert_eq!(v.pre, map_id, "the job's pre is round 0 of the map phase");
        assert_eq!(v.rules, none.rules().id());
        assert_eq!(counter(&shard, "verify.reparsed"), Some(0), "one parse");
        // This run's shard: the content id of the observer's last entry.
        let last = record.jobs.iter().rfind(|j| j.observer == o).unwrap();
        assert_eq!(last.shard, Some(id));
        assert_eq!(last.verify.unwrap().frontend_runs, 1);
    }
}

// spec/verify.md §7, §7.1, §5.2 steps 4–6: a changed callee in one
// observer: `mismatch` there, `verified` in the other; status 1; the
// finding named; one line on standard error; the text and the JSON
// against goldens after ids, paths and times are masked.
#[test]
fn s7_changed_callee_mismatch_localised() {
    let f = two_units("callee");
    let plan = f.parse();
    f.write("post/u0.cpp", &U0.replace("h(1)", "h('1')"));
    let mut s = Vec::new();
    let (out, report) = f.verify_report(&plan, &image(&f, &mut s));
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [1, 0, 1, 0, 0, 0, 0]);
    let g = groups(&report);
    assert!(g.iter().any(|(k, n)| k == "changed" && n == "f0(old::S *)"), "{g:?}");
    let u0 = Fixture::text(&f.path("s/u0.cpp"));
    let nv = get(&report, "not_verified").as_array().unwrap();
    assert_eq!(nv.len(), 1);
    assert_eq!((str_at(&nv[0], "main"), str_at(&nv[0], "state")), (u0.as_str(), "mismatch"));
    let total = u64_at(&nv[0], "findings");
    assert!(total > 0);
    assert_eq!(
        out.stderr_lines(),
        [format!("slip: mismatch: {u0}: {total} finding(s), 0 indeterminate")]
    );
    let (o0, _) = f.observers(&plan)[0].clone();
    let (shard, _) = f.shard(&plan, "verify", 0, &o0);
    assert_eq!(counter(&shard, "verify.reparsed"), Some(1), "only the pre-image");
    let record = Fixture::run_record(&out);
    let measured = record.jobs.iter().rfind(|j| j.observer == o0).unwrap().verify.unwrap();
    assert_eq!(measured.frontend_runs, 2, "cold pre and post, no third run for names");
    assert!(!measured.pre_cached);
    golden("mismatch.txt", &mask(&out.stdout, &f.root));
    golden(
        "mismatch.json",
        &mask(&std::fs::read_to_string(f.path("report.json")).unwrap(), &f.root),
    );
}

// spec/verify.md §7 `not_parsed`: the post-image does not parse where the
// pre-image did. Status 1.
#[test]
fn s7_not_parsed() {
    let f = two_units("not-parsed");
    let plan = f.parse();
    f.write("post/u1.cpp", "#include \"a.h\"\nint f1() { return h(2) +; }\n");
    let mut s = Vec::new();
    let (out, report) = f.verify_report(&plan, &image(&f, &mut s));
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [1, 0, 0, 1, 0, 0, 0]);
    let record = Fixture::run_record(&out);
    assert!(record.jobs.iter().all(|j| j.verify.unwrap().frontend_runs == 1));
    let u1 = Fixture::text(&f.path("s/u1.cpp"));
    let lines = out.stderr_lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].starts_with(&format!("slip: not_parsed: {u1}: ")), "{lines:?}");
}

// spec/verify.md §7 `never_parsed`: the pre-image did not parse (its map
// shard is `diagnosed`) and neither does the post-image; nothing is known
// to have changed: incomplete, status 4.
#[test]
fn s7_never_parsed_is_incomplete() {
    let f = two_units("never-parsed");
    f.both("u1.cpp", "#include \"a.h\"\nint f1() { return h(2) +; }\n");
    let plan = f.parse();
    let (out, report) = f.verify_report(&plan, &[]);
    assert_verdict(&out, &report, "incomplete");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 1, 0]);
    let u1 = Fixture::text(&f.path("s/u1.cpp"));
    assert!(out.stderr.starts_with(&format!("slip: never_parsed: {u1}: ")), "{out:?}");
}

// spec/verify.md §7 `unverifiable`, §5.3 P1: an observer the map phase
// did not run over has no pre shard. Incomplete, status 4, the reason on
// standard error.
#[test]
fn s7_unverifiable_without_a_map_shard() {
    let f = two_units("unverifiable");
    let plan = f.parse_with(&["--only", "u0.cpp"]);
    let (out, report) = f.verify_report(&plan, &[]);
    assert_verdict(&out, &report, "incomplete");
    assert_eq!(states(&report), [1, 0, 0, 0, 1, 0, 0]);
    let u1 = Fixture::text(&f.path("s/u1.cpp"));
    assert_eq!(out.stderr_lines(), [format!("slip: unverifiable: {u1}: pre-image: no map shard")]);
}

// spec/verify.md §7 `failed`, spec/exec.md §5.4: a worker killed for its
// memory cap leaves a `failed` shard; the run is incomplete, status 4.
// Since Kiln WP-4077 (`be8f3b948`) shrinks `kiln-front-end`'s default stack
// under `RLIMIT_AS`, the two-line `u1.cpp` no longer hits the 2 GiB
// address-space cap on spawn and finishes faster than the 50 ms RSS sampler.
// Give `post/u1.cpp` a macro expansion (`S5` = 2^32 statements) that can never
// fit in the cap, so verify's worker is deterministically killed by the 1 MiB
// RSS cap (or `RLIMIT_AS`) while `f.parse()` still succeeds on `s/u1.cpp`.
#[test]
fn s7_failed_by_the_memory_cap() {
    let f = two_units("failed");
    let plan = f.parse();
    f.write(
        "post/u1.cpp",
        "#include \"a.h\"\n\
         #define S1(x) x; x; x; x\n\
         #define S2(x) S1(S1(x))\n\
         #define S3(x) S2(S2(x))\n\
         #define S4(x) S3(S3(x))\n\
         #define S5(x) S4(S4(x))\n\
         int f1() { int k = h(2) + old::e2; S5(k += 1); return k; }\n",
    );
    let mut s = Vec::new();
    let mut args = image(&f, &mut s);
    args.extend([
        "--memory",
        "16G",
        "--observer-memory",
        "1M",
        "--worker-stack",
        "4M",
        "--only",
        "u1",
    ]);
    let (out, report) = f.verify_report(&plan, &args);
    assert_verdict(&out, &report, "incomplete");
    assert_eq!(states(&report), [0, 0, 0, 0, 0, 0, 1]);
    let u1 = Fixture::text(&f.path("s/u1.cpp"));
    assert!(out.stderr.contains(&format!("slip: failed: {u1}: ")), "{out:?}");
    let (o1, _) = f.observers(&plan)[1].clone();
    let (shard, id) = f.shard(&plan, "verify", 0, &o1);
    assert_eq!(shard.outcome.status, Status::Failed);
    let last = Fixture::run_record(&out).jobs.into_iter().rfind(|j| j.observer == o1).unwrap();
    assert_eq!(last.shard, Some(id), "the failed shard is this run's");
}

// spec/exec.md §8.7: a run over an empty selection is incomplete, with the
// warning of §8.2.
#[test]
fn s8_7_empty_selection_is_incomplete() {
    let f = two_units("empty");
    let plan = f.parse();
    let (out, report) = f.verify_report(&plan, &["--only", "nothing-matches"]);
    assert_verdict(&out, &report, "incomplete");
    assert_eq!(states(&report), [0; 7]);
    assert_eq!(out.value("selected"), Some("0 of 2"));
    assert_eq!(
        out.stderr,
        "slip: warning: the selection keeps none of the plan's 2 observer(s); the phase runs \
         over nothing\n"
    );
}

// spec/exec.md §6 "Estimate": the first verify of a store starts each unit with an
// estimate from the unit's peak in the map before it (rule 2, F = 3.25), and the next
// verify with one from its peak in the first (rule 1, 1.25).
#[test]
fn s6_first_verify_is_estimated_from_the_map() {
    use slip_model::Phase;

    let f = two_units("estimate");
    let plan = f.parse();
    let id = Digest::from_hex(&plan).unwrap();
    let store = Store::open(&f.path("store"), Access::Shared).unwrap();
    let map = RunRecord::from_bytes(&store.latest_run(&id, Phase::Map).unwrap().unwrap()).unwrap();
    drop(store);
    let peak = |run: &RunRecord, o: &Digest| {
        let peaks = run.jobs.iter().filter(|j| j.observer == *o).map(|j| j.peak_rss);
        peaks.max().filter(|p| *p != 0).expect("a measured peak")
    };
    let estimates = |run: &RunRecord| -> Vec<(Digest, u64)> {
        run.jobs.iter().map(|j| (j.observer, j.estimate)).collect()
    };
    let (first, _) = f.verify_report(&plan, &[]);
    let first = Fixture::run_record(&first);
    assert_eq!(first.jobs.len(), 2);
    for (o, estimate) in estimates(&first) {
        let expected = 13 * peak(&map, &o) / 5;
        assert_eq!(estimate, expected + expected / 4, "from the map");
    }
    let (second, _) = f.verify_report(&plan, &["--round", "1"]);
    for (o, estimate) in estimates(&Fixture::run_record(&second)) {
        let expected = peak(&first, &o);
        assert_eq!(estimate, expected + expected / 4, "from the first verify");
    }
}

// spec/exec.md §8.7 `--round`: the pre shards are always round 0 of the
// map phase; a round run again has its shards replaced and its report
// names the round.
#[test]
fn s8_7_a_round_run_again() {
    let f = two_units("round");
    let plan = f.parse();
    let (out, report) = f.verify_report(&plan, &["--round", "5"]);
    assert_verdict(&out, &report, "verified");
    assert_eq!(u64_at(&report, "round"), 5);
    assert_eq!(out.value("round"), Some("5"));
    let (o0, _) = f.observers(&plan)[0].clone();
    let (_, first) = f.shard(&plan, "verify", 5, &o0);
    // Again, with a mismatch this time: the shard of round 5 is replaced.
    f.write("post/u0.cpp", &U0.replace("h(1)", "h('1')"));
    let mut s = Vec::new();
    let mut args = image(&f, &mut s);
    args.extend(["--round", "5"]);
    let (out, report) = f.verify_report(&plan, &args);
    assert_verdict(&out, &report, "not_verified");
    let (shard, second) = f.shard(&plan, "verify", 5, &o0);
    assert_ne!(first, second);
    assert_eq!(shard.verdict.unwrap().kind, VerdictKind::Mismatch);
    assert!(!f.shard_path(&plan, "verify", 0, &o0).exists(), "round 0 was never run");
}

// spec/exec.md §8.7 `--findings`, `--locate`: they reach every job (the
// worker's command line) and the report states them.
#[test]
fn s8_7_findings_and_locate() {
    let f = two_units("limits");
    let plan = f.parse();
    relocate_in_post(&f);
    let mut s = Vec::new();
    let mut args = image(&f, &mut s);
    args.extend(["--findings", "1", "--locate", "0", "--only", "u0"]);
    let (out, report) = f.verify_report(&plan, &args);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!((u64_at(&report, "limit"), u64_at(&report, "locate")), (1, 0));
    assert_eq!(u64_at(&report, "findings.listed"), 1);
    assert!(u64_at(&report, "findings.total") > 1);
    // `--locate 0`: no name, and no third parse.
    assert_eq!(groups(&report)[0].1, "");
    let (o0, _) = f.observers(&plan)[0].clone();
    let (shard, _) = f.shard(&plan, "verify", 0, &o0);
    assert_eq!(counter(&shard, "verify.reparsed"), Some(1));
    assert_eq!(shard.verdict.unwrap().findings.len(), 1);
}

// spec/exec.md §8.7 `--report`: written to a file beside it and renamed
// over what was there; nothing else is left in its directory.
#[test]
fn s8_7_report_replaced_whole() {
    let f = two_units("report");
    let plan = f.parse();
    std::fs::create_dir_all(f.path("out")).unwrap();
    f.write("out/r.json", "old contents");
    let out = f.verify(&plan, &["--report", "out/r.json"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(out.value("report"), Some("out/r.json"));
    let report = json::parse(&std::fs::read(f.path("out/r.json")).unwrap()).unwrap();
    assert_eq!(str_at(&report, "verdict"), "verified");
    assert_eq!(str_at(&report, "run"), out.value("run").unwrap());
    let names: Vec<_> =
        std::fs::read_dir(f.path("out")).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names, ["r.json"]);
    // Replaced, not rewritten: the path names a new file afterwards, and a
    // second name of the old file still names the old one. (Compared by
    // inode: on a mount that confuses the names of a hard-linked file the
    // old name reads the new file's contents after the rename,
    // spec/harness.md §11.4; nothing reads either name's contents.)
    let ino = |name: &str| std::fs::metadata(f.path(name)).unwrap().ino();
    std::fs::hard_link(f.path("out/r.json"), f.path("out/old.json")).unwrap();
    let before = ino("out/r.json");
    let second = f.verify(&plan, &["--report", "out/r.json"]);
    assert_eq!(second.code(), Some(0), "{second:?}");
    assert_ne!(ino("out/r.json"), before, "a new file was renamed over the path");
    assert_eq!(ino("out/old.json"), before);
    // Without `--report`, no `report` line.
    let out = f.verify(&plan, &[]);
    assert_eq!(out.value("report"), None);
}

// ----- verify: declared changes ---------------------------------------------------

/// `slip declare --owned s` over `relocate old => :: <to>` (a namespace
/// rule from the global namespace to the global namespace), written to
/// `name`: the run's files are the subject tree (`spec/verify.md` §2,
/// §2.1, §2.3).
fn relocation(f: &Fixture, plan: &str, name: &str, to: &str) -> Declared {
    f.write("reloc.txt", &format!("relocate old => :: {to}\n"));
    let mut s = Vec::new();
    let mut args = vec![
        "declare",
        "--plan",
        plan,
        "--store",
        "store",
        "--from",
        "reloc.txt",
        "--out",
        name,
        "--owned",
        "s",
    ];
    args.extend(image(f, &mut s));
    let out = f.slip(&args);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let declared = Declared::from_bytes(&std::fs::read(f.path(name)).unwrap()).unwrap();
    assert_eq!(declared.rules().rules().len(), 1);
    declared
}

// spec/verify.md §2.1, §5.2 step 1: the post-image is digested WITH the
// declared rules. A relocation through the whole path (`slip parse`, an
// edited copy of the tree, the declared file, `slip verify --root --post
// --declared`). The file is made here (`relocation`), as `slip declare`
// makes it from `relocate old => :: fresh` once it gives the run's files
// (WP-111; until then it cannot write a rule: a version 2 `DECL` with
// rules must have `files`). With the rule every observer's verdict is `verified`
// with no finding at all; without `--declared`, or with a wrong rule, the
// relocated entities show as removed and added. One callee changed on top
// of the relocation shows a finding that is not indeterminate.
//
// The run's report under rules (WP-121 writes `binding` and `rule_use`):
// both observers `verified`, the run `verified`, status 0. WP-111: no
// observer is stale for the namespace rule (spec/verify.md §9.2 "Stale for
// a namespace rule": nothing owned is left in `old`, nothing is kept),
// and the report no longer has the `unchecked` member or line (until
// WP-111 it listed the rule there, the verdict unchanged).
#[test]
fn s2_relocation_through_the_whole_path() {
    let f = two_units("relocation");
    let plan = f.parse();
    relocate_in_post(&f);
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let declared = relocation(&f, &plan, "d.decl", "fresh");
    let observers = f.observers(&plan);

    // With the rule.
    let mut with = img.clone();
    with.extend(["--declared", "d.decl"]);
    let (out, report) = f.verify_report(&plan, &with);
    assert_eq!(str_at(&report, "rules"), declared.rules_id().to_string());
    for (o, main) in &observers {
        let (shard, _) = f.shard(&plan, "verify", 0, o);
        let v = shard.verdict.as_ref().unwrap();
        assert_eq!(v.kind, VerdictKind::Verified, "{main}: {:?}", v.findings);
        assert_eq!((v.total, v.rules), (0, declared.rules_id()), "{main}");
    }
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [2, 0, 0, 0, 0, 0, 0]);
    assert_eq!(out.value("agreement"), Some("rules 1 stale 0 unused 0"));
    assert!(!out.stdout.contains("not checked"), "{out:?}");
    let agreement = get(&report, "agreement").as_object().unwrap();
    let members: Vec<&str> = agreement.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(members, ["rules", "stale", "unused"]);

    // Without it: the same post-image shows the relocated entities changed.
    let (out, report) = f.verify_report(&plan, &img);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 2, 0, 0, 0, 0]);
    let g = groups(&report);
    assert!(g.contains(&("removed".to_owned(), "old::S".to_owned())), "{g:?}");
    assert!(g.contains(&("added".to_owned(), "fresh::S".to_owned())), "{g:?}");

    // A wrong rule (the namespace moved to another name): not verified at
    // the job.
    relocation(&f, &plan, "w.decl", "other");
    let mut wrong = img.clone();
    wrong.extend(["--declared", "w.decl"]);
    f.verify(&plan, &wrong);
    for (o, main) in &observers {
        let (shard, _) = f.shard(&plan, "verify", 0, o);
        let v = shard.verdict.unwrap();
        assert_eq!(v.kind, VerdictKind::Mismatch, "{main}");
        assert!(v.findings.iter().any(|x| real(x.kind)), "{main}: {:?}", v.findings);
    }

    // The relocation and one callee changed: a finding that is not
    // indeterminate, in that observer only.
    f.write("post/u0.cpp", &U0.replace("old::", "fresh::").replace("h(1)", "h('1')"));
    f.verify(&plan, &with);
    let (shard, _) = f.shard(&plan, "verify", 0, &observers[0].0);
    let v = shard.verdict.unwrap();
    assert_eq!(v.kind, VerdictKind::Mismatch);
    assert!(v.findings.iter().any(|x| x.kind == FindingKind::Changed), "{:?}", v.findings);
    let (shard, _) = f.shard(&plan, "verify", 0, &observers[1].0);
    assert_eq!(shard.verdict.unwrap().kind, VerdictKind::Verified);
}

// spec/verify.md §7.1, spec/exec.md §8.7 (WP-112 R3): `--strict-names`
// on the command line. A relocation of a function that returns its
// `__PRETTY_FUNCTION__`: without the option the run is `verified` and the
// report notes the name-derived string; with it the note is a finding,
// the observer `mismatch`, the run not verified (status 1).
#[test]
fn s7_1_strict_names_on_the_command_line() {
    let f = Fixture::new("strict-names");
    let header = "#pragma once\nnamespace old {\n\
                  inline const char *who() { return __PRETTY_FUNCTION__; }\n}\n";
    f.write("s/a.h", header);
    f.write("post/a.h", &header.replace("namespace old", "namespace fresh"));
    f.write("s/u0.cpp", "#include \"a.h\"\nconst char *f0() { return old::who(); }\n");
    f.write("post/u0.cpp", "#include \"a.h\"\nconst char *f0() { return fresh::who(); }\n");
    f.db(&["u0.cpp"]);
    let plan = f.parse();
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    relocation(&f, &plan, "d.decl", "fresh");
    let mut with = img.clone();
    with.extend(["--declared", "d.decl"]);

    let (out, report) = f.verify_report(&plan, &with);
    assert_verdict(&out, &report, "verified");
    assert_eq!(u64_at(&report, "names_changed.total"), 1, "{report:?}");
    assert!(out.stdout.contains("note: name-derived string changed: "), "{out:?}");
    assert_eq!(get(&report, "findings.groups").as_array().unwrap().len(), 0, "{report:?}");

    with.push("--strict-names");
    let (out, report) = f.verify_report(&plan, &with);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0]);
    let g = get(&report, "findings.groups").as_array().unwrap();
    assert_eq!(g.len(), 1, "{report:?}");
    assert_eq!(g[0].get("kind").unwrap().as_str(), Some("names_changed"), "{report:?}");
}

// spec/verify.md §4.4, spec/digest.md §9 "The names digest" (WP-125 item
// 2): a function template passes its `__PRETTY_FUNCTION__` on, and the
// post-image respells its parameter type (`decltype(ns::S::value)` to
// `decltype(::ns::S::value)`, which the instantiation's string prints).
// Nothing is declared and every unit's digest is equal, so the run is
// `verified`; the report notes the one instantiation, by its key's name.
#[test]
fn s4_4_names_note_for_a_respelled_template_parameter() {
    let f = Fixture::new("respelled-template");
    let pre = "namespace ns { struct S { static int value; }; }\n\
               void take(const char *);\n\
               template <class T> void h(T, decltype(ns::S::value)) { take(__PRETTY_FUNCTION__); }\n\
               void u() { h(1, 1); }\n";
    f.write("s/u0.cpp", pre);
    f.write("post/u0.cpp", &pre.replace("decltype(ns::", "decltype(::ns::"));
    f.db(&["u0.cpp"]);
    let plan = f.parse();
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let (out, report) = f.verify_report(&plan, &img);
    assert_verdict(&out, &report, "verified");
    assert_eq!(u64_at(&report, "names_changed.total"), 1, "{report:?}");
    let notes: Vec<&str> = out
        .stdout
        .lines()
        .filter(|l| l.starts_with("note: name-derived string changed: "))
        .collect();
    assert_eq!(notes.len(), 1, "{out:?}");
    assert!(
        notes[0].starts_with("note: name-derived string changed: h<int>(int, int) @ "),
        "{out:?}"
    );
    assert_eq!(get(&report, "findings.groups").as_array().unwrap().len(), 0, "{report:?}");
}

// spec/verify.md §2.3 `m(P')`: a `relocate` whose parent is named as the
// post-image has it (`fresh`, which only the post-images declare) is
// resolved through the post-images' records: the class moved into the
// relocated namespace under a new name verifies at every job with the
// file `slip declare` wrote, and does not without that line.
#[test]
fn s2_3_relocate_into_a_parent_of_the_post_image() {
    let f = two_units("parent");
    let plan = f.parse();
    let moved = |t: &str| {
        t.replace("namespace old", "namespace fresh")
            .replace("struct S", "struct T")
            .replace("old::S", "fresh::T")
            .replace("S *s", "T *s")
            .replace("old::", "fresh::")
    };
    f.write("post/a.h", &moved(HEADER));
    f.write("post/u0.cpp", &moved(U0));
    f.write("post/u1.cpp", &moved(U1));
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let observers = f.observers(&plan);
    for (text, verified) in [
        ("relocate old => :: fresh\nrelocate old::S => fresh :: T\n", true),
        ("relocate old => :: fresh\n", false),
    ] {
        f.write("t.txt", text);
        let mut extra = img.clone();
        extra.extend(["--owned", "s"]);
        let out = declare(&f, &plan, "t.txt", &extra);
        assert_eq!(out.code(), Some(0), "{out:?}");
        let mut args = img.clone();
        args.extend(["--declared", "d.decl"]);
        f.verify(&plan, &args);
        for (o, main) in &observers {
            let v = f.shard(&plan, "verify", 0, o).0.verdict.unwrap();
            let want = if verified { VerdictKind::Verified } else { VerdictKind::Mismatch };
            assert_eq!(v.kind, want, "{text}{main}: {:?}", v.findings);
        }
    }
}

// The declaration permits the whole change by outcome. The strict
// verdict and exit status still tell the caller it needs an outcome check.
#[test]
fn s2_2_exemption_through_the_whole_path() {
    let f = two_units("exemption");
    let plan = f.parse();
    f.write("post/u0.cpp", &U0.replace("h(1)", "h(1) + 1"));
    f.write("changed.txt", "changed f0(old::S *)\n");
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut args = vec![
        "declare",
        "--plan",
        &plan,
        "--store",
        "store",
        "--from",
        "changed.txt",
        "--out",
        "c.decl",
    ];
    args.extend(&img);
    let out = f.slip(&args);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(out.value("changed"), Some("1"));
    let declared = Declared::from_bytes(&std::fs::read(f.path("c.decl")).unwrap()).unwrap();
    let key = declared.changed()[0];

    let mut with = img.clone();
    with.extend(["--declared", "c.decl"]);
    let (out, report) = f.verify_report(&plan, &with);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(str_at(&report, "outcome_verdict"), "verified_by_outcome");
    assert_eq!(out.value("outcome_verdict"), Some("verified_by_outcome"));
    assert_eq!(states(&report), [2, 0, 0, 0, 0, 0, 0]);
    let ex = get(&report, "exemptions").as_array().unwrap();
    assert_eq!(ex.len(), 1);
    assert_eq!(
        (str_at(&ex[0], "list"), str_at(&ex[0], "key")),
        ("changed", key.to_string().as_str())
    );
    assert_eq!(u64_at(&ex[0], "observers"), 1);
    assert_eq!(str_at(&ex[0], "scope"), "whole_entity");
    assert!(out.stdout.contains("declared whole_entity"));
    assert_eq!(
        out.value("exemption"),
        Some(format!("changed {} observers 1", &key.to_string()[..16]).as_str())
    );
    let (o0, _) = f.observers(&plan)[0].clone();
    let (shard, _) = f.shard(&plan, "verify", 0, &o0);
    assert_eq!(shard.verdict.unwrap().used, vec![key]);
    // The post shard's inputs are the post tree's files (the job's roots).
    let post = Fixture::text(&f.path("post"));
    let inputs = f.shard(&plan, "verify", 0, &o0).0.inputs.unwrap();
    assert!(inputs.iter().any(|i| i.path == format!("{post}/u0.cpp").into_bytes()), "{inputs:?}");

    let (out, report) = f.verify_report(&plan, &img);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(get(&report, "exemptions").as_array().unwrap().len(), 0);
}

// ----- verify: input errors (spec/exec.md §8.7's table, §8.5) ------------------------

#[test]
fn s8_7_input_errors() {
    let f = two_units("input");
    let plan = f.parse();
    let s = Fixture::text(&f.path("s"));
    let store = Fixture::text(&f.path("store"));
    let expect = |out: Out, line: String| {
        assert_eq!(out.code(), Some(3), "{out:?}");
        assert_eq!(out.stderr, format!("{line}\n"), "{out:?}");
        assert_eq!(out.stdout, "", "{out:?}");
    };
    let runs = f.verify_runs(&plan);

    // The declared file.
    expect(
        f.verify(&plan, &["--declared", "missing.decl"]),
        "slip: missing.decl: No such file or directory (os error 2)".into(),
    );
    f.write("bad.decl", "not a container");
    let why = Declared::from_bytes(b"not a container").unwrap_err();
    expect(f.verify(&plan, &["--declared", "bad.decl"]), format!("slip: bad.decl: {why}"));
    // A container of another kind is no DECL.
    let plan_file = f.path("store/plans").join(format!("{plan}.plan"));
    let plan_text = Fixture::text(&plan_file);
    let why = Declared::from_bytes(&std::fs::read(&plan_file).unwrap()).unwrap_err();
    expect(f.verify(&plan, &["--declared", &plan_text]), format!("slip: {plan_text}: {why}"));

    // The image.
    expect(
        f.verify(&plan, &["--root", "nope", "--post", "post"]),
        "slip: verify: image: nope: No such file or directory (os error 2)".into(),
    );
    f.write("a-file", "");
    expect(
        f.verify(&plan, &["--root", "s", "--post", "a-file"]),
        "slip: verify: image: a-file: not a directory".into(),
    );
    // A subject root under another subject root (a post root under a
    // subject root is an image: WP-052's G5 decides what it may hold).
    std::fs::create_dir_all(f.path("s/inner")).unwrap();
    std::fs::create_dir_all(f.path("a-dir")).unwrap();
    expect(
        f.verify(&plan, &["--root", "s", "--post", "post", "--root", "s/inner", "--post", "a-dir"]),
        format!("slip: verify: image: {s}/inner lies under {s}"),
    );
    expect(
        f.verify(&plan, &["--root", "s", "--post", "s"]),
        format!("slip: verify: image: {s} is a root of the image twice"),
    );

    // The declared file is read before the image is made.
    expect(
        f.verify(&plan, &["--declared", "missing.decl", "--root", "nope", "--post", "post"]),
        "slip: missing.decl: No such file or directory (os error 2)".into(),
    );

    // The plan (§8.5's forms).
    expect(
        f.verify("ffff0000", &[]),
        format!("slip: plan ffff0000: no plan in the store {store} has an id starting with it"),
    );

    // No map run of the plan: a plan published by `slip plan` only.
    let g = two_units("input-no-map");
    let out = g.slip(&["plan", "--db", "cdb.json", "--store", "store"]);
    let other = out.value("plan").unwrap().to_owned();
    let gs = Fixture::text(&g.path("store"));
    expect(
        g.verify(&other, &[]),
        format!(
            "slip: verify: plan {other} has no map run in the store {gs}; run slip parse first"
        ),
    );
    // ... after the image is made.
    expect(
        g.verify(&other, &["--root", "nope", "--post", "post"]),
        "slip: verify: image: nope: No such file or directory (os error 2)".into(),
    );

    // The round of a transform's run is refused; another round is not.
    publish_transform_run(&f.path("store"), &plan, 3);
    expect(
        f.verify(&plan, &["--round", "3"]),
        format!(
            "slip: verify: round 3 of plan {plan} is the round of a transform's run; slip verify \
             does not replace its shards"
        ),
    );
    assert!(!f.path("store/shards").join(&plan).join("verify.3").exists());
    assert_eq!(f.verify_runs(&plan), runs, "no input error ran the phase");
    assert_eq!(f.verify(&plan, &["--round", "4"]).code(), Some(0));
}

// spec/verify.md §2.1 (WP-103): a declared file whose rule table holds a
// rule §2.1 refuses (here a rule on a specialisation) is an input error
// of `verify` before any job is planned and before the image is made:
// status 3, the rule's index and the reason, no run, nothing published.
#[test]
fn s2_1_refused_rule_is_an_input_error() {
    use slip_model::keys::{KeyKind, Name, Parent, RULE_ON_SPECIALISATION, Rule};
    let f = two_units("refused");
    let plan = f.parse();
    let id = |s: &str| Name::Identifier(s.as_bytes().to_vec());
    let rule = |kind, from: &str, to: &str| Rule {
        parent: Parent::Root,
        kind,
        name: id(from),
        disc: None,
        to_parent: Parent::Root,
        to_name: id(to),
    };
    let declared = Declared::new(
        vec![rule(KeyKind::Namespace, "old", "fresh"), rule(KeyKind::Specialisation, "W", "W2")],
        vec![],
        vec![],
        vec![],
    )
    .unwrap()
    .with_files(Some(Ownership {
        owned: vec![f.root.to_str().unwrap().as_bytes().to_vec()],
        readonly: vec![],
    }));
    assert_eq!(declared.rules().refused(), Some((1, RULE_ON_SPECIALISATION)));
    std::fs::write(f.path("r.decl"), declared.to_bytes()).unwrap();
    let published =
        |f: &Fixture| std::fs::read_dir(f.path("store/declared")).map_or(0, Iterator::count);
    let before = published(&f);
    for extra in [
        &["--declared", "r.decl"][..],
        &["--declared", "r.decl", "--root", "nope", "--post", "post"],
    ] {
        let out = f.verify(&plan, extra);
        assert_eq!(out.code(), Some(3), "{out:?}");
        assert_eq!(out.stderr, format!("slip: r.decl: rule 1: {RULE_ON_SPECIALISATION}\n"));
        assert_eq!(out.stdout, "");
    }
    assert_eq!(f.verify_runs(&plan), 0, "no job was planned");
    assert_eq!(published(&f), before, "the refused file is not published");
}

/// A transform run record of `plan` and `round`, made with `slip_model`
/// and published with `Store::publish_transform_run`.
fn publish_transform_run(store: &Path, plan: &str, round: u64) {
    use slip_model::transform_run::TransformRun;
    let plan = Digest::from_hex(plan).unwrap();
    let record = TransformRun {
        tool_slip: "s".into(),
        tool_kiln: "k".into(),
        plan,
        round,
        transform: Digest([0x77; 32]),
        edits: None,
        declared: None,
        overlay: None,
        result: None,
        started_unix_ns: 7,
        wall_ns: 1,
        steps: vec![],
    };
    let store = Store::open(store, Access::Shared).unwrap();
    store.publish_transform_run(&plan, round, 7, &record.to_bytes()).unwrap();
}

// ----- declare (spec/exec.md §8.8, spec/verify.md §2.3) -------------------------------

/// `slip declare --plan <plan> --store store --from <from> --out d.decl`
/// over the identity image and `extra`.
fn declare(f: &Fixture, plan: &str, from: &str, extra: &[&str]) -> Out {
    let mut args =
        vec!["declare", "--plan", plan, "--store", "store", "--from", from, "--out", "d.decl"];
    args.extend(extra);
    f.slip(&args)
}

// §8.8: the output, and the container written.
#[test]
fn s8_8_declare_output() {
    let f = two_units("declare-out");
    let plan = f.parse();
    relocate_in_post(&f);
    f.write(
        "t.txt",
        "relocate old => :: fresh\nchanged h(int)\nremoved [function] h(char)\ncreated fresh::g(fresh::S *)\nkept h(int)\n",
    );
    let mut s = Vec::new();
    let mut extra = image(&f, &mut s);
    extra.extend(["--owned", "s"]);
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(out.stderr, "");
    let bytes = std::fs::read(f.path("d.decl")).unwrap();
    let d = Declared::from_bytes(&bytes).unwrap();
    assert_eq!(
        out.stdout,
        format!(
            "declared {}\nrules {} 1\nchanged 1\ncreated 1\nremoved 1\nkept 1\n\
             changed {h_int} [function] h(int) pre\n\
             removed {} [function] h(char) pre\n\
             created {} [function] fresh::g(fresh::S *) post\n\
             kept {h_int} [function] h(int) pre\n",
            content_id(&bytes).unwrap(),
            d.rules_id(),
            &d.removed()[0].to_string()[..16],
            &d.created()[0].to_string()[..16],
            h_int = &d.kept()[0].to_string()[..16],
        )
    );
    // WP-220 fix round 2 (§8.8): one line per bound line, its key's 16
    // hex digits, kind, name and image; `kept` and `changed` name one key.
    assert_eq!(d.changed(), d.kept());
    assert_eq!(d.files(), Some(&Ownership { owned: vec![real_path(&f, "s")], readonly: vec![] }));
}

/// The one line of an error of §2.3: `slip: <text file>:<line>: <error>:
/// <detail>`, status 1, nothing written.
fn line_error(f: &Fixture, plan: &str, text: &str, extra: &[&str]) -> String {
    f.write("t.txt", text);
    let _ = std::fs::remove_file(f.path("d.decl"));
    let out = declare(f, plan, "t.txt", extra);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert_eq!(out.stdout, "", "{out:?}");
    assert!(!f.path("d.decl").exists(), "nothing is written on an error");
    let lines = out.stderr_lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    lines[0].to_owned()
}

// §2.3 "Errors": each error, with its line number and its exact line; the
// first syntax error wins over an earlier resolution error.
#[test]
fn s2_3_declare_errors() {
    let f = Fixture::new("declare-errors");
    f.both(
        "a.h",
        "#pragma once\nstruct S { int v; };\nint S_;\nstruct T {};\nint T;\n\
         struct C { C operator+(C); };\nvoid k(int);\ntemplate <class X> int tt(X) { return 0; }\n\
         extern \"C\" int cfn(int);\n",
    );
    f.both("u0.cpp", "#include \"a.h\"\nint f0() { return tt(1); }\n");
    f.db(&["u0.cpp"]);
    let plan = f.parse();
    assert_eq!(
        line_error(&f, &plan, "\n# a comment\nfrobnicate S\n", &[]),
        "slip: t.txt:3: syntax: unknown keyword `frobnicate`"
    );
    assert_eq!(
        line_error(&f, &plan, "changed nothing_here\nrelocate S => :: \n", &[]),
        "slip: t.txt:2: syntax: `` is neither an identifier nor `=`"
    );
    assert_eq!(
        line_error(&f, &plan, "changed k(int)\nchanged nothing_here\n", &[]),
        "slip: t.txt:2: no unit: no unit of the pre-images is named `nothing_here`, and no \
         unit's name contains `nothing_here`"
    );
    assert_eq!(
        line_error(&f, &plan, "changed T\n", &[]),
        "slip: t.txt:1: ambiguous: units named `T` in the pre-images have 2 keys, of the kinds \
         class, variable"
    );
    assert_eq!(
        line_error(&f, &plan, "changed [class] T\nchanged [variable] T\nchanged [class] T\n", &[]),
        "slip: t.txt:3: duplicate: a second `changed` line for `T`"
    );
    assert_eq!(
        line_error(&f, &plan, "relocate C::operator+(C) => C :: plus\n", &["--owned", "s"]),
        "slip: t.txt:1: not renamable: `C::operator+(C)` has a name of the form `operator`, not \
         an identifier: it can be relocated with `=` only"
    );
    assert_eq!(
        line_error(
            &f,
            &plan,
            "relocate k(int) => :: k2\nrelocate k(int) => :: k2\n",
            &["--owned", "s"]
        ),
        "slip: t.txt:2: duplicate: the rule of `k(int)` matches what the rule of an earlier \
         `relocate` line matches"
    );
    // §2.1 (WP-103): a rule on a specialisation.
    assert_eq!(
        line_error(&f, &plan, "relocate tt<int>(int) => :: uu\n", &["--owned", "s"]),
        "slip: t.txt:1: refused: the rule of `tt<int>(int)` is refused: a rule may not match a \
         specialisation: its key follows its template's"
    );
    // WP-111: a dependency entity (the header read-only), and a line that
    // relocates the new parent of a line above it.
    assert_eq!(
        line_error(&f, &plan, "relocate S => :: S2\n", &["--owned", "s", "--readonly", "s/a.h"]),
        "slip: t.txt:1: dependency entity: `S` is a dependency entity (a declaration of it is in \
         a read-only file, or it is a specialisation or an implicit member of one): no rule \
         renames it"
    );
    // §2.3: an entity with C language linkage is renamed with the parent
    // `c_linkage`; a parent that resolves to nothing is still an error.
    assert_eq!(
        line_error(
            &f,
            &plan,
            "changed k(int)\nrelocate cfn(int) => nowhere :: cfn2\n",
            &["--owned", "s"]
        ),
        "slip: t.txt:2: no unit: no unit of the post-images is named `nowhere`, and no unit's \
         name contains `nowhere`"
    );
    assert_eq!(
        line_error(
            &f,
            &plan,
            "relocate k(int) => C :: k2\nrelocate S => :: C\n",
            &["--owned", "s"]
        ),
        "slip: t.txt:2: order: the rule of `S` relocates `C`, or a namespace or class around it, \
         which line 1 resolved as a new parent without it: this line must come before line 1"
    );
    // `Fallback` has no source that makes it (`slip_digest` records:
    // no walk gives a fallback key today); it is tested over records in
    // `tests/declare.rs`.
}

// §2.3 "Errors", WP-111 review F1: the errors and the note of "One way to
// each key" (`spec/verify.md` §2.1), over `s2_3_declare_errors`'s files.
#[test]
fn s2_3_declare_one_way_to_each_key() {
    let f = Fixture::new("declare-one-way");
    f.both(
        "a.h",
        "#pragma once\nstruct S { int v; };\nint S_;\nstruct T {};\nint T;\n\
         struct C { C operator+(C); };\nvoid k(int);\ntemplate <class X> int tt(X) { return 0; }\n\
         extern \"C\" int cfn(int);\n",
    );
    f.both("u0.cpp", "#include \"a.h\"\nint f0() { return tt(1); }\n");
    f.db(&["u0.cpp"]);
    let plan = f.parse();
    // WP-111 review F1: two lines whose rules produce one key, the
    // message naming the earlier line; an identity rule, refused.
    assert_eq!(
        line_error(
            &f,
            &plan,
            "relocate k(int) => :: k2\nchanged S\nrelocate k(int) => :: k3\n",
            &["--owned", "s"]
        ),
        "slip: t.txt:3: duplicate: the rule of `k(int)` produces the key the rule of line 1 \
         produces: two entities of the post-image cannot both be this one of the pre-image (a \
         namespace split in two is declared per member or per nested namespace)"
    );
    assert_eq!(
        line_error(&f, &plan, "relocate S => :: =\n", &["--owned", "s"]),
        "slip: t.txt:1: refused: the rule of `S` is refused: a rule may not produce the key it \
         matches: it changes nothing"
    );
    // §2.3, §8.8: a C function moved without a new name writes no rule,
    // and a note says so; the status is 0.
    f.write("t.txt", "changed k(int)\nrelocate cfn(int) => :: =\n");
    let _ = std::fs::remove_file(f.path("d.decl"));
    let out = declare(&f, &plan, "t.txt", &["--owned", "s"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(
        out.stderr,
        "slip: note: t.txt:2: the entity has C language linkage and keeps its name: the move \
         changes no key, and the line writes no rule\n"
    );
    assert!(out.stdout.contains("\nchanged 1\n"), "{out:?}");
    assert!(out.stdout.lines().nth(1).is_some_and(|l| l.ends_with(" 0")), "{out:?}");
}

// §8.8: input errors (status 3, nothing written): an unreadable text, a
// text that is not UTF-8, an unwritable `--out`, a selection of none or
// more than 64 observers, a refused image.
#[test]
fn s8_8_declare_input_errors() {
    let f = two_units("declare-input");
    let plan = f.parse();
    let expect = |out: Out, line: &str| {
        assert_eq!(out.code(), Some(3), "{out:?}");
        assert_eq!(out.stderr, format!("{line}\n"));
        assert_eq!(out.stdout, "");
        assert!(!f.path("d.decl").exists());
    };
    expect(
        declare(&f, &plan, "missing.txt", &[]),
        "slip: missing.txt: No such file or directory (os error 2)",
    );
    f.write("latin1.txt", "");
    std::fs::write(f.path("latin1.txt"), b"changed caf\xe9\n").unwrap();
    let out = declare(&f, &plan, "latin1.txt", &[]);
    assert_eq!(out.code(), Some(3), "{out:?}");
    assert!(out.stderr.starts_with("slip: latin1.txt: the text is not UTF-8 ("), "{out:?}");
    f.write("t.txt", "changed h(int)\n");
    let out = f.slip(&[
        "declare",
        "--plan",
        &plan,
        "--store",
        "store",
        "--from",
        "t.txt",
        "--out",
        "no/such/dir/d.decl",
    ]);
    assert_eq!(out.code(), Some(3), "{out:?}");
    assert_eq!(out.stderr, "slip: no/such/dir/d.decl: No such file or directory (os error 2)\n");
    expect(
        declare(&f, &plan, "t.txt", &["--only", "nothing-matches"]),
        "slip: declare: the selection keeps 0 of the plan's 2 observer(s); declare parses every \
         one in this process and needs from 1 to 64",
    );
    expect(
        declare(&f, &plan, "t.txt", &["--root", "s", "--post", "s"]),
        &format!(
            "slip: declare: image: {} is a root of the image twice",
            Fixture::text(&f.path("s"))
        ),
    );

    // 65 observers: refused before any parse.
    let g = Fixture::new("declare-65");
    g.both("a.h", "int h(int);\n");
    let files: Vec<String> = (0..65).map(|i| format!("u{i}.cpp")).collect();
    for name in &files {
        g.both(name, "#include \"a.h\"\n");
    }
    g.db(&files.iter().map(String::as_str).collect::<Vec<_>>());
    let out = g.slip(&["plan", "--db", "cdb.json", "--store", "store"]);
    let big = out.value("plan").unwrap().to_owned();
    g.write("t.txt", "changed h(int)\n");
    let out = declare(&g, &big, "t.txt", &[]);
    assert_eq!(out.code(), Some(3), "{out:?}");
    assert_eq!(
        out.stderr,
        "slip: declare: the selection keeps 65 of the plan's 65 observer(s); declare parses \
         every one in this process and needs from 1 to 64\n"
    );
    let out = declare(&g, &big, "t.txt", &["--limit", "64"]);
    assert_eq!(out.code(), Some(0), "64 is within the bound: {out:?}");
}

// §8.8: an image that does not parse contributes no record and is a
// warning, which does not change the status.
#[test]
fn s8_8_declare_warning_for_an_image_that_does_not_parse() {
    let f = two_units("declare-warn");
    f.both("u1.cpp", "#include \"a.h\"\nint f1() { return h(2) +; }\n");
    let plan = f.parse();
    let out = declare(&f, &plan, "t.txt", &[]);
    assert_eq!(out.code(), Some(3), "no text yet");
    f.write("t.txt", "changed f0(old::S *)\n");
    let out = declare(&f, &plan, "t.txt", &[]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let u1 = Fixture::text(&f.path("s/u1.cpp"));
    assert_eq!(out.stderr, format!("slip: warning: declare: {u1}: the pre-image is diagnosed\n"));
    assert_eq!(out.value("changed"), Some("1"));
    // A name only the unit that does not parse has is no unit.
    f.write("t.txt", "changed f1()\n");
    let out = declare(&f, &plan, "t.txt", &[]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(out.stderr.contains("slip: t.txt:1: no unit: "), "{out:?}");

    // Post-images, which a `relocate` with a parent and a `created` line
    // both need: one that does not parse is warned about once, and the
    // second pass does not parse it again; the others give the records.
    f.write("post/u0.cpp", "#include \"a.h\"\nint f0(old::S *s) { return +; }\n");
    f.write("post/u1.cpp", U1);
    f.write("t.txt", "relocate old::S => old :: S2\ncreated h(int)\n");
    let mut s = Vec::new();
    let mut extra = image(&f, &mut s);
    extra.extend(["--owned", "s"]);
    let out = declare(&f, &plan, "t.txt", &extra);
    let u0 = Fixture::text(&f.path("s/u0.cpp"));
    assert_eq!(
        out.stderr_lines().iter().filter(|l| l.starts_with("slip: warning: ")).collect::<Vec<_>>(),
        [
            &format!("slip: warning: declare: {u0}: the post-image is diagnosed").as_str(),
            &format!("slip: warning: declare: {u1}: the pre-image is diagnosed").as_str(),
        ],
        "{out:?}"
    );
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(
        (out.value("created"), out.value("rules").map(|r| &r[65..])),
        (Some("1"), Some("1"))
    );
}

/// The real path of `rel` in the fixture, as `Ownership` holds it.
fn real_path(f: &Fixture, rel: &str) -> Vec<u8> {
    std::fs::canonicalize(f.path(rel)).unwrap().to_str().unwrap().as_bytes().to_vec()
}

// §8.8, spec/verify.md §2.1, §2.3: the run's files. A `relocate` line
// without `--owned` is a usage error before anything is read but the text
// (a plan that does not exist is not looked at); without a `relocate`
// line the options are optional and, when given, carried; entries are
// made real paths (a symbolic link resolved), and one that does not
// exist, or that is both owned and read-only, is an input error.
#[test]
fn s8_8_declare_files() {
    let f = two_units("declare-files");
    let plan = f.parse();
    f.write("t.txt", "changed h(int)\nrelocate old => :: fresh\n");
    for p in [plan.as_str(), "no-such-plan"] {
        let out = declare(&f, p, "t.txt", &[]);
        assert_eq!(out.code(), Some(2), "{out:?}");
        assert_eq!(out.stderr_lines()[0], "slip: a relocate line needs the run's files: --owned");
        assert!(!f.path("d.decl").exists());
    }
    // A syntax error in the text is reported first: it is the text's.
    f.write("t.txt", "relocate old => fresh\n");
    assert_eq!(declare(&f, &plan, "t.txt", &[]).code(), Some(1));

    // No rule: the options are checked, and not written (`spec/verify.md`
    // §2 rule 6: `files` is present exactly when there is a rule).
    f.write("t.txt", "changed h(int)\n");
    let read =
        |f: &Fixture| Declared::from_bytes(&std::fs::read(f.path("d.decl")).unwrap()).unwrap();
    assert_eq!(declare(&f, &plan, "t.txt", &[]).code(), Some(0));
    assert_eq!(read(&f).files(), None);
    std::os::unix::fs::symlink("s", f.path("link")).unwrap();
    let out = declare(&f, &plan, "t.txt", &["--owned", "link"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(read(&f).files(), None);
    // With a rule, as real paths: `link` is `s`, given twice.
    f.write("t.txt", "changed h(int)\nrelocate old => :: fresh\n");
    // Given out of order: sorted.
    let out = declare(
        &f,
        &plan,
        "t.txt",
        &["--owned", "link", "--readonly", "link/u1.cpp", "--readonly", "s/a.h", "--owned", "s"],
    );
    assert_eq!(out.code(), Some(0), "{out:?}");
    let files = Ownership {
        owned: vec![real_path(&f, "s")],
        readonly: vec![real_path(&f, "s/a.h"), real_path(&f, "s/u1.cpp")],
    };
    assert_eq!(read(&f).files(), Some(&files));

    let _ = std::fs::remove_file(f.path("d.decl"));
    let out = declare(&f, &plan, "t.txt", &["--owned", "nope"]);
    assert_eq!(out.code(), Some(3), "{out:?}");
    assert_eq!(out.stderr, "slip: nope: No such file or directory (os error 2)\n");
    let out = declare(&f, &plan, "t.txt", &["--owned", "s", "--readonly", "link"]);
    assert_eq!(out.code(), Some(3), "{out:?}");
    assert_eq!(
        out.stderr,
        format!("slip: {}: given as --owned and as --readonly\n", Fixture::text(&f.path("s")))
    );
    assert!(!f.path("d.decl").exists());
}

// spec/verify.md §2.1, §2.3: `relocate` naming a namespace only a
// read-only file declares. `declare` accepts the line (`DependencyEntity`
// is for an entity that is not a namespace: a namespace's rule applies in
// the owned view, WP-111); its rule matches nothing, since every member of
// the namespace is a dependency entity: every observer mismatches, the
// relocated entities shown as removed and added; the run is not verified
// and reports the rule unused. A member of it, relocated, is refused.
#[test]
fn s2_1_rule_naming_a_dependency_entity_matches_nothing() {
    let f = two_units("dependency-entity");
    let plan = f.parse();
    relocate_in_post(&f);
    f.write("t.txt", "relocate old => :: fresh\n");
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut extra = img.clone();
    extra.extend(["--owned", "s", "--readonly", "s/a.h"]);
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(out.value("rules").map(|r| &r[65..]), Some("1"));
    let mut with = img.clone();
    with.extend(["--declared", "d.decl"]);
    let (out, report) = f.verify_report(&plan, &with);
    for (o, main) in &f.observers(&plan) {
        let v = f.shard(&plan, "verify", 0, o).0.verdict.unwrap();
        assert_eq!(v.kind, VerdictKind::Mismatch, "{main}");
    }
    // The run (WP-121): both observers `mismatch`, status 1, and the rule
    // unused, since no observer used it (spec/verify.md §9.2).
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 2, 0, 0, 0, 0]);
    assert_eq!(out.value("agreement"), Some("rules 1 stale 0 unused 1"));
    assert_eq!(out.value("unused rule"), Some("0"));
    f.write("t.txt", "relocate old::S => old :: S2\n");
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(
        out.stderr.starts_with("slip: t.txt:1: dependency entity: `old::S` is a dependency entity"),
        "{out:?}"
    );
}

// WP-140, `spec/verify.md` "Open questions" (a reference to a namespace
// that two views key): `old` relocated into `fresh`, which read-only
// `dep/d.h` also opens, with an owned alias and an owned using-directive
// redirected from `old` to `fresh`. A reference writes the namespace's own
// WP-140 / WP-143: `using namespace old;` and `namespace L = old;`
// redirected to `fresh` (which `dep/d.h` also opens). Before WP-143 both
// mismatched without declarations; with WP-143 alternates, `relocate old
// => :: fresh` alone verifies (and reports the informational `surplus`
// count for the two owned references). When `old` also has a dependency
// part (`dep/old.h`, A4 + C2), neither reference is whole for `old`, so
// both still fail closed without declarations, and declaring `changed L`,
// `removed <using_directive old>`, `created <using_directive fresh>`
// verifies by outcome through the declared alias.
#[test]
fn wp140_redirected_references_declared() {
    // Part 1 (WP-143 turnover): no dependency `old` -> verifies without
    // declarations, and reports `surplus rule 0 references 2 observers 1`.
    let f = Fixture::new("wp140-references");
    f.both("dep/d.h", "namespace fresh { struct D {}; }\n");
    let pre = "#include \"dep/d.h\"\nnamespace old { int f(int x) { return x; } }\nnamespace L = old;\nusing namespace old;\nint u0() { return L::f(1) + f(2); }\n";
    f.write("s/u0.cpp", pre);
    f.write("post/u0.cpp", &pre.replace("old", "fresh"));
    f.db(&["u0.cpp"]);
    let plan = f.parse();
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut extra = img.clone();
    extra.extend(["--owned", "s", "--readonly", "s/dep"]);
    let mut with = img.clone();
    with.extend(["--declared", "d.decl"]);
    f.write("t.txt", "relocate old => :: fresh\n");
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let (out, report) = f.verify_report(&plan, &with);
    assert_verdict(&out, &report, "verified");
    assert_eq!(out.value("agreement"), Some("rules 1 stale 0 unused 0"), "{out:?}");
    assert!(out.stdout.contains("\nsurplus rule 0 references 2 observers 1\n"), "{out:?}");
    assert_eq!(
        json::write_compact(get(&report, "agreement.surplus")).unwrap(),
        r#"[{"rule":0,"references":2,"observers":1}]"#
    );

    // Part 2 (A4 + C2): `old` also has a dependency part -> fails closed
    // without declarations; declaring `changed L` and the directive's
    // removal/creation verifies by outcome.
    let f = Fixture::new("wp140-references-both-deps");
    f.both("dep/d.h", "namespace fresh { struct D {}; }\n");
    f.both("dep/old.h", "namespace old { int dep_fn(); }\n");
    let pre = "#include \"dep/d.h\"\n#include \"dep/old.h\"\nnamespace old { int f(int x) { return x; } }\nnamespace L = old;\nusing namespace old;\nint u0() { return L::f(1) + f(2); }\n";
    f.write("s/u0.cpp", pre);
    f.write(
        "post/u0.cpp",
        &pre.replace("namespace old", "namespace fresh")
            .replace("= old", "= fresh")
            .replace("using namespace old", "using namespace fresh"),
    );
    f.db(&["u0.cpp"]);
    let plan = f.parse();
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut extra = img.clone();
    extra.extend(["--owned", "s", "--readonly", "s/dep"]);
    let mut with = img.clone();
    with.extend(["--declared", "d.decl"]);
    f.write("t.txt", "relocate old => :: fresh\n");
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let (out, report) = f.verify_report(&plan, &with);
    assert_verdict(&out, &report, "not_verified");
    let mut found = groups(&report);
    found.sort();
    assert_eq!(
        found,
        [
            ("added".to_owned(), "<using_directive fresh>".to_owned()),
            ("changed".to_owned(), "L".to_owned()),
            ("removed".to_owned(), "<using_directive old>".to_owned()),
        ],
        "{out:?}"
    );
    f.write(
        "t.txt",
        "relocate old => :: fresh\nchanged L\nremoved <using_directive old>\ncreated <using_directive fresh>\n",
    );
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let (out, report) = f.verify_report(&plan, &with);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(str_at(&report, "outcome_verdict"), "verified_by_outcome");
    assert!(groups(&report).is_empty());
    assert_eq!(out.value("agreement"), Some("rules 1 stale 0 unused 0"), "{out:?}");
}

/// A dependency also has a part of `old`, so an alias of it names another set of parts after
/// the move and its unit differs. The outcome tier accepts that alone: the alias has to name
/// the moved namespace, and a name written through it is compared where it is written.
#[test]
fn an_alias_of_a_split_namespace_is_accepted_by_outcome() {
    let part = "namespace old { inline int g(long) { return 50; } struct D {}; }\n\
                namespace other { inline int g(int) { return 7; } }\n";
    let program = |name: &str, target: &str, body: &str| {
        format!(
            "#include \"dep/d.h\"\nnamespace {name} {{ int g(int) {{ return 7; }} }}\n\
             namespace L = {target};\nint u() {{ return {body}; }}\n"
        )
    };
    let (seven, long) = ("L::g(1)", "L::g(1L)");
    let changed = |name: &str| ("changed".to_owned(), name.to_owned());
    let char = "L::g('a')";
    // The last text is the dependency's own part of the destination. The first two are right.
    for (tag, pre, target, post, left, fresh) in [
        ("right", seven, "fresh", seven, vec![changed("L")], ""),
        ("populated", seven, "fresh", seven, vec![changed("L")], "inline int z() { return 50; }"),
        // A better overload there: the alias is right and the call is not.
        (
            "clash",
            char,
            "fresh",
            char,
            vec![changed("L"), changed("u()")],
            "inline int g(char) { return 50; }",
        ),
        // The alias alone, at a namespace that did not move.
        ("other", "7", "other", "7", vec![changed("L")], ""),
        // The alias is right. The call named the dependency's overload, and names the moved
        // one after the move: its own unit says so.
        ("use", long, "fresh", long, vec![changed("L"), changed("u()")], ""),
        ("other-use", seven, "other", seven, vec![changed("L"), changed("u()")], ""),
    ] {
        for standard in ["c++20", "c++23"] {
            let f = Fixture::new(&format!("alias-by-outcome-{tag}-{standard}"));
            f.both("dep/d.h", &format!("{part}namespace fresh {{ {fresh} }}\n"));
            f.write("s/u0.cpp", &program("old", "old", pre));
            f.write("post/u0.cpp", &program("fresh", target, post));
            f.db_std(&["u0.cpp"], standard);
            let plan = f.parse();
            let mut s = Vec::new();
            let image = image(&f, &mut s);
            f.write("t.txt", "relocate old => :: fresh\n");
            let mut extra = image.clone();
            extra.extend(["--owned", "s", "--readonly", "s/dep"]);
            let out = declare(&f, &plan, "t.txt", &extra);
            assert_eq!(out.code(), Some(0), "{out:?}");
            let mut with = image.clone();
            with.extend(["--declared", "d.decl"]);
            let (out, report) = f.verify_report(&plan, &with);
            assert_verdict(&out, &report, "not_verified");
            let accepted = matches!(tag, "right" | "populated");
            assert_eq!(by_outcome(&report), accepted, "{tag} {standard}: {out:?}");
            let mut found = groups(&report);
            found.sort();
            assert_eq!(found, left, "{tag} {standard}: {out:?}");
            let listed = report.get("verified_by_outcome").is_some();
            assert_eq!(listed, accepted, "{tag} {standard}: {out:?}");
        }
    }
}

/// `slip_digest` `wp141_a5_two_views_fail_the_directive_and_hold_the_alias` with uses of the
/// alias. A dependency opens both namespaces. Clang 19 and GCC 13 give for the moved function 7
/// and 7, for the overload that is in both namespaces 1 and 4. The last use does not compile
/// after the move, and its place is named. The alias itself is right each time, and the use
/// has its own row where the image parses.
#[test]
fn wp141_a_use_of_an_alias_that_two_shared_namespaces_answer_has_its_own_row() {
    let dep = "namespace legacy { struct Old {}; inline int k(Old) { return 3; }\n\
               inline int h(int) { return 1; } }\n\
               namespace acme { inline int h(int) { return 4; } }\n";
    let program = |name: &str, body: &str| {
        format!(
            "#include \"dep/d.h\"\nnamespace {name} {{ int g(int) {{ return 7; }} }}\n\
             namespace L = {name};\nint u() {{ return {body}; }}\n"
        )
    };
    for (tag, body, refused) in
        [("moved", "L::g(0)", false), ("both", "L::h(0)", true), ("gone", "L::k({})", true)]
    {
        for standard in ["c++20", "c++23"] {
            let f = Fixture::new(&format!("alias-two-shared-{tag}-{standard}"));
            f.both("dep/d.h", dep);
            f.write("s/u0.cpp", &program("legacy", body));
            f.write("post/u0.cpp", &program("acme", body));
            f.db_std(&["u0.cpp"], standard);
            let plan = f.parse();
            let mut s = Vec::new();
            let image = image(&f, &mut s);
            f.write("t.txt", "relocate legacy => :: acme\n");
            let mut extra = image.clone();
            extra.extend(["--owned", "s", "--readonly", "s/dep"]);
            let out = declare(&f, &plan, "t.txt", &extra);
            assert_eq!(out.code(), Some(0), "{out:?}");
            let mut with = image.clone();
            with.extend(["--declared", "d.decl"]);
            let (out, report) = f.verify_report(&plan, &with);
            assert_verdict(&out, &report, "not_verified");
            assert_eq!(by_outcome(&report), !refused, "{tag} {standard}: {out:?}");
            let own_row = groups(&report).contains(&("changed".to_owned(), "u()".to_owned()));
            assert_eq!(own_row, tag == "both", "{tag} {standard}: {out:?}");
            let gone = "u0.cpp:4:21: no member named 'k' in namespace 'acme'";
            assert_eq!(out.stderr.contains(gone), tag == "gone", "{tag} {standard}: {out:?}");
        }
    }
}

/// The alias is written to `fresh` although `k`, which it reached, stays in `old`. Another
/// class moved to `fresh`, and a dependency opens both namespaces. `text` is what stands before
/// the value, with `@` for the namespace that moves.
#[track_caller]
fn alias_without_what_it_reached(tag: &str, text: &str, value: &str, refused: bool) {
    let dep = "namespace old { struct D {}; }\n\
               namespace fresh { constexpr int k(int) { return 50; } }\n";
    let owned = "constexpr int k(int) { return 7; }";
    for standard in ["c++20", "c++23"] {
        let f = Fixture::new(&format!("alias-without-{tag}-{standard}"));
        f.both("dep/d.h", dep);
        let program = |openings: &str, name: &str| {
            let text = text.replace('@', name);
            format!("#include \"dep/d.h\"\n{openings}\n{text}\nint u() {{ return {value}; }}\n")
        };
        let before = format!("namespace old {{ {owned} struct Z {{}}; }}");
        let after = format!("namespace old {{ {owned} }} namespace fresh {{ struct Z {{}}; }}");
        f.write("s/u0.cpp", &program(&before, "old"));
        f.write("post/u0.cpp", &program(&after, "fresh"));
        f.db_std(&["u0.cpp"], standard);
        let plan = f.parse();
        let mut s = Vec::new();
        let image = image(&f, &mut s);
        f.write("t.txt", "relocate old => :: fresh\n");
        let mut extra = image.clone();
        extra.extend(["--owned", "s", "--readonly", "s/dep"]);
        let out = declare(&f, &plan, "t.txt", &extra);
        assert_eq!(out.code(), Some(0), "{out:?}");
        let mut with = image.clone();
        with.extend(["--declared", "d.decl"]);
        let (out, report) = f.verify_report(&plan, &with);
        assert_verdict(&out, &report, "not_verified");
        assert_eq!(by_outcome(&report), !refused, "{tag} {standard}: {out:?}");
        let found = groups(&report);
        assert!(found.iter().any(|(_, name)| name.ends_with('L')), "{tag} {standard}: {out:?}");
        let own_row = found.iter().any(|(_, name)| !name.ends_with('L'));
        assert_eq!(own_row, refused, "{tag} {standard}: {out:?}");
    }
}

/// Clang 19 and GCC 13 give for each use 7 before and 50 after. The use is refused where it is
/// written.
#[test]
fn an_alias_turned_without_what_it_reached_is_refused_at_each_use() {
    let alias = "namespace L = @;";
    let template = "template <class T> int t(T x) { return L::k(x); }";
    let constant = "template <int N = L::k(1)> int t() { return N; }";
    for (tag, user, value) in [
        ("call", "", "L::k(1)"),
        ("dependent", template, "t(1)"),
        ("using", "using L::k;", "k(1)"),
        ("directive", "using namespace L;", "k(1)"),
        ("constant", constant, "t()"),
    ] {
        alias_without_what_it_reached(tag, &format!("{alias}\n{user}"), value, true);
    }
}

/// A wrong alias that nothing uses is accepted: every value is 7 before and after, and no use
/// of it differs.
#[test]
fn an_alias_turned_without_what_it_reached_is_accepted_when_nothing_uses_it() {
    alias_without_what_it_reached("unused", "namespace L = @;", "7", false);
}

/// The same for an alias in a block that moves.
#[test]
fn an_unused_alias_in_a_moved_block_is_accepted_without_what_it_reached() {
    alias_without_what_it_reached("block", "namespace @ { namespace L = @; }", "7", false);
}

/// The same for an alias that only a macro names, and nothing expands the macro.
#[test]
fn an_alias_named_only_in_an_unexpanded_macro_is_accepted_without_what_it_reached() {
    let text = "namespace L = @;\n#define K L::k(1)";
    alias_without_what_it_reached("macro", text, "7", false);
}

/// An alias is accepted only where each occurrence of the source has one in the same file of
/// the image. The value is 7 before and after: the call names the dependency's part of `old`.
#[test]
fn an_alias_line_that_the_image_drops_or_puts_elsewhere_is_refused() {
    let dep = "#pragma once\nnamespace old::in { inline int d() { return 7; } }\n\
               namespace fresh::in { inline int d() { return 50; } }\n";
    let owned = "#include \"dep/d.h\"\nnamespace @::in { inline int f() { return 7; } }\n";
    let line = "namespace L = @::in;\n";
    let twice = format!("{line}{line}");
    // What `a.h` and `u0.cpp` have of the alias, before and after.
    for (tag, before, after, accepted) in [
        ("both", ["", &*twice], ["", &*twice], true),
        ("dropped", ["", &twice], ["", line], false),
        ("elsewhere", [line, ""], ["", line], false),
    ] {
        for standard in ["c++20", "c++23"] {
            let f = Fixture::new(&format!("alias-lines-{tag}-{standard}"));
            f.both("dep/d.h", dep);
            for (dir, name, [header, unit]) in [("s", "old", before), ("post", "fresh", after)] {
                f.write(&format!("{dir}/h.h"), &owned.replace('@', name));
                f.write(&format!("{dir}/a.h"), &header.replace('@', name));
                let unit = unit.replace('@', name);
                let text = format!(
                    "#include \"h.h\"\n#include \"a.h\"\n{unit}int u() {{ return old::in::d(); }}\n"
                );
                f.write(&format!("{dir}/u0.cpp"), &text);
            }
            f.db_std(&["u0.cpp"], standard);
            let plan = f.parse();
            let mut s = Vec::new();
            let image = image(&f, &mut s);
            f.write("t.txt", "relocate old => :: fresh\n");
            let mut extra = image.clone();
            extra.extend(["--owned", "s", "--readonly", "s/dep"]);
            let out = declare(&f, &plan, "t.txt", &extra);
            assert_eq!(out.code(), Some(0), "{out:?}");
            let mut with = image.clone();
            with.extend(["--declared", "d.decl"]);
            let (out, report) = f.verify_report(&plan, &with);
            assert_verdict(&out, &report, "not_verified");
            assert_eq!(by_outcome(&report), accepted, "{tag} {standard}: {out:?}");
            assert_eq!(groups(&report), [("changed".to_owned(), "L".to_owned())], "{out:?}");
        }
    }
}

/// An alias is accepted where something of the namespace it named is at the new one, or where
/// that namespace has nothing anywhere. It keeps its finding where all of it stays, also where
/// the destination has names of its own there. No program uses the alias, so each returns 7.
#[test]
fn an_alias_keeps_its_finding_where_nothing_of_its_target_has_arrived() {
    let (k, z) = ("constexpr int k(int) { return 7; }", "struct Z {};");
    let own = "namespace fresh { constexpr int w(int) { return 50; } }";
    let same = "namespace fresh { constexpr int k(int) { return 50; } }";
    let part = "namespace old { struct D {}; }";
    let both = format!("{part} {own}");
    let old = format!("namespace old {{ {k} {z} }}");
    let stays = format!("{old} namespace fresh {{ }}");
    let arrived = format!("namespace old {{ {k} }} namespace fresh {{ {z} }}");
    let some_inside = format!("namespace old {{ {k} }} namespace fresh::n {{ {z} }}");
    let inside = format!("namespace old {{ {k} namespace n {{ {z} }} }}");
    let (empty, moved) = ("namespace old { }", "namespace fresh { }");
    for (tag, dep, before, after, accepted) in [
        ("empty", "", &*old, &*stays, false),
        ("dest", own, &old, &stays, false),
        ("dest-same-name", same, &old, &stays, false),
        ("part-dest", &both, &old, &stays, false),
        ("arrived", "", &old, &arrived, true),
        ("arrived-dest", own, &old, &arrived, true),
        ("arrived-inside", own, &inside, &some_inside, true),
        ("nowhere", "", empty, moved, true),
        ("nowhere-part", part, empty, moved, true),
    ] {
        for standard in ["c++20", "c++23"] {
            let f = Fixture::new(&format!("alias-arrived-{tag}-{standard}"));
            f.both("dep/d.h", &format!("{dep}\n"));
            let program = |openings: &str, name: &str| {
                format!(
                    "#include \"dep/d.h\"\n{openings}\nnamespace L = {name};\n\
                     int u() {{ return 7; }}\n"
                )
            };
            f.write("s/u0.cpp", &program(before, "old"));
            f.write("post/u0.cpp", &program(after, "fresh"));
            f.db_std(&["u0.cpp"], standard);
            let plan = f.parse();
            let mut s = Vec::new();
            let image = image(&f, &mut s);
            f.write("t.txt", "relocate old => :: fresh\n");
            let mut extra = image.clone();
            extra.extend(["--owned", "s", "--readonly", "s/dep"]);
            let out = declare(&f, &plan, "t.txt", &extra);
            assert_eq!(out.code(), Some(0), "{out:?}");
            let mut with = image.clone();
            with.extend(["--declared", "d.decl"]);
            let (out, report) = f.verify_report(&plan, &with);
            let right = str_at(&report, "verdict") == "verified" || by_outcome(&report);
            assert_eq!(right, accepted, "{tag} {standard}: {out:?} {:?}", groups(&report));
        }
    }
}

// WP-143 Fix Round 1 (MF1 + SF2):
// 1. C7 in O1: pre has both `using namespace legacy;` and `using namespace acme;`;
//    post keeps `using namespace acme;` (with alternate `legacy`). Neither written
//    sum nor alternate sum matches pre's sum, so the group MUST enter `G` and run
//    step 1a in `verify_job.rs` (killing the `&[]` mutant on `post_alts`). Adding
//    `int other() { return 2; }` mismatches with `added other()`.
// 2. D1 header (`a.h`) beside D2 header (`b.h`) in O1: `a.h` matches by alternate
//    sum while `b.h` matches by written sum and offers a non-matching alternate,
//    so `post.tu != pre.tu` and `post.alt.tu != pre.tu`, yet `G` is empty and
//    `at_sums` returns `Equal` -> `verified` (MF1).
#[test]
fn wp143_c7_through_g_and_d1_beside_d2() {
    // Part 1: C7 in O1 (good -> verified through G + step 1a; bad -> added other()).
    let f = Fixture::new("wp143-c7-o1");
    f.both("dep/new_dep.h", "namespace acme { struct Dep {}; }\n");
    f.write(
        "s/main.cpp",
        "#include \"dep/new_dep.h\"\nnamespace legacy { int g(int x) { return x; } }\nusing namespace legacy;\nusing namespace acme;\nint user() { return g(1) + (int)sizeof(Dep); }\n",
    );
    f.write(
        "post/main.cpp",
        "#include \"dep/new_dep.h\"\nnamespace acme { int g(int x) { return x; } }\nusing namespace acme;\nint user() { return g(1) + (int)sizeof(Dep); }\n",
    );
    f.db(&["main.cpp"]);
    let plan = f.parse();
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut extra = img.clone();
    extra.extend(["--owned", "s", "--readonly", "s/dep"]);
    let mut with = img.clone();
    with.extend(["--declared", "d.decl"]);
    f.write("t.txt", "relocate legacy => :: acme\n");
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let (out, report) = f.verify_report(&plan, &with);
    assert_verdict(&out, &report, "verified");

    // Bad C7: good plus `int other() { return 2; }`.
    f.write(
        "post/main.cpp",
        "#include \"dep/new_dep.h\"\nnamespace acme { int g(int x) { return x; } }\nusing namespace acme;\nint user() { return g(1) + (int)sizeof(Dep); }\nint other() { return 2; }\n",
    );
    let (out, report) = f.verify_report(&plan, &with);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(groups(&report), [("added".to_owned(), "other()".to_owned())], "{out:?}");

    // Part 2 (MF1): D1 header (`a.h`) beside D2 header (`b.h`) in O1 -> verified.
    let f = Fixture::new("wp143-d1-beside-d2");
    f.both("dep/new_dep.h", "namespace acme { struct Dep {}; }\n");
    f.write("s/a.h", "namespace legacy { int g(int x); }\nusing namespace legacy;\n");
    f.write("post/a.h", "namespace acme { int g(int x); }\nusing namespace acme;\n");
    f.both("b.h", "using namespace acme;\n");
    f.write(
        "s/main.cpp",
        "#include \"dep/new_dep.h\"\n#include \"a.h\"\n#include \"b.h\"\nnamespace legacy { int g(int x) { return x; } }\nint user() { return g(1) + (int)sizeof(Dep); }\n",
    );
    f.write(
        "post/main.cpp",
        "#include \"dep/new_dep.h\"\n#include \"a.h\"\n#include \"b.h\"\nnamespace acme { int g(int x) { return x; } }\nint user() { return g(1) + (int)sizeof(Dep); }\n",
    );
    f.db(&["main.cpp"]);
    let plan = f.parse();
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut extra = img.clone();
    extra.extend(["--owned", "s", "--readonly", "s/dep"]);
    let mut with = img.clone();
    with.extend(["--declared", "d.decl"]);
    f.write("t.txt", "relocate legacy => :: acme\n");
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let (out, report) = f.verify_report(&plan, &with);
    assert_verdict(&out, &report, "verified");
}

// WP-143 Fix Round 1 (SF3) & WP-141 F6:
// 1. F3 missing second guard (`namespace acme {}` omitted in O2 with no owned
//    member of `acme`): `slip verify` reports `added <using_directive acme>`
//    with the note `add an owned opening `namespace acme {}` before the directives`
//    in both the text output and the JSON report (`where.post.what`).
// 2. C2 (`Output::namespace_parts`): dropping `using namespace legacy;` in O2
//    attaches the missing-namespace note (`does not name `legacy` ...`) to
//    `added <using_directive acme>` in both text and JSON.
#[test]
fn wp143_f3_opening_note_and_part_note_in_report() {
    // Part 1: F3 missing second guard (documented refusal with note).
    let f = Fixture::new("wp143-f3-note");
    f.both("dep/old_dep.h", "namespace legacy { struct Old {}; int h(Old); }\n");
    f.both("dep/new_dep.h", "namespace acme { struct Dep {}; }\n");
    f.write("s/use.h", "using namespace legacy;\n");
    f.write("post/use.h", "namespace legacy {}\nusing namespace acme;\nusing namespace legacy;\n");
    f.both(
        "main.cpp",
        "#include \"dep/old_dep.h\"\n#include \"dep/new_dep.h\"\n#include \"use.h\"\nint user() { return h(Old{}); }\n",
    );
    f.db(&["main.cpp"]);
    let plan = f.parse();
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut extra = img.clone();
    extra.extend(["--owned", "s", "--readonly", "s/dep"]);
    let mut with = img.clone();
    with.extend(["--declared", "d.decl"]);
    f.write("t.txt", "relocate legacy => :: acme\n");
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let (out, report) = f.verify_report(&plan, &with);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(
        groups(&report),
        [("added".to_owned(), "<using_directive acme>".to_owned())],
        "{out:?}"
    );
    let expected_note = "add an owned opening `namespace acme {}` before the directives";
    assert!(
        out.stdout.contains(expected_note),
        "F3 note missing from text report:\n{}",
        out.stdout
    );
    let finding_groups = get(&report, "findings.groups").as_array().unwrap();
    assert_eq!(finding_groups.len(), 1);
    let post_what = finding_groups[0]
        .get("where")
        .and_then(|w| w.get("post"))
        .and_then(|p| p.get("what"))
        .and_then(Value::as_str)
        .unwrap_or("");
    assert_eq!(post_what, expected_note, "F3 note missing from JSON report: {report:?}");

    // Part 2: C2 (`Output::namespace_parts` note reaches both text and JSON).
    let f = Fixture::new("wp143-c2-part-note");
    f.both("dep/old_dep.h", "namespace legacy { struct Old {}; int h(Old); }\n");
    f.both("dep/new_dep.h", "namespace acme { struct Dep {}; }\n");
    f.write(
        "s/main.cpp",
        "#include \"dep/old_dep.h\"\n#include \"dep/new_dep.h\"\nnamespace legacy { int g(int x) { return x; } }\nusing namespace legacy;\nint user() { return g(1); }\n",
    );
    f.write(
        "post/main.cpp",
        "#include \"dep/old_dep.h\"\n#include \"dep/new_dep.h\"\nnamespace acme { int g(int x) { return x; } }\nusing namespace acme;\nint user() { return g(1); }\n",
    );
    f.db(&["main.cpp"]);
    let plan = f.parse();
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut extra = img.clone();
    extra.extend(["--owned", "s", "--readonly", "s/dep"]);
    let mut with = img.clone();
    with.extend(["--declared", "d.decl"]);
    f.write("t.txt", "relocate legacy => :: acme\n");
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let (out, report) = f.verify_report(&plan, &with);
    assert_verdict(&out, &report, "not_verified");
    assert!(
        out.stdout.contains("does not name `legacy`"),
        "namespace_parts note missing from text report:\n{}",
        out.stdout
    );
    let finding_groups = get(&report, "findings.groups").as_array().unwrap();
    let added = finding_groups
        .iter()
        .find(|g| g.get("kind").and_then(Value::as_str) == Some("added"))
        .expect("added finding");
    let post_what = added
        .get("where")
        .and_then(|w| w.get("post"))
        .and_then(|p| p.get("what"))
        .and_then(Value::as_str)
        .unwrap_or("");
    assert!(
        post_what.contains("does not name `legacy`"),
        "namespace_parts note missing from JSON report: {added:?}"
    );
}

// WP-140 review F4: a namespace's unit in the owned view is reported under
// the name its key denotes and the namespace it is a part of. u1 is
// untouched and writes a using-directive in the dependency's `fresh`, so
// `fresh` holds something owned there and has a unit keyed `old`, with no
// partner in u1's pre-image: `added old (the owned part of fresh)`. The
// name is what `slip declare` takes: `created` of it, and the directive
// moved under it declared, verifies; `kept` of it is accepted and exempts
// nothing.
#[test]
fn wp140_a_view_unit_is_named_by_its_key_and_its_namespace() {
    let f = Fixture::new("wp140-view-name");
    f.both("dep/d.h", "namespace fresh { struct D {}; }\nnamespace other { int o(); }\n");
    let u0 = "#include \"dep/d.h\"\nnamespace old { int f(int x) { return x; } }\nint u0() { return old::f(1); }\n";
    f.write("s/u0.cpp", u0);
    f.write("post/u0.cpp", &u0.replace("old", "fresh"));
    f.both(
        "u1.cpp",
        "#include \"dep/d.h\"\nnamespace fresh { using namespace other; }\nint u1() { return 1; }\n",
    );
    f.db(&["u0.cpp", "u1.cpp"]);
    let plan = f.parse();
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut extra = img.clone();
    extra.extend(["--owned", "s", "--readonly", "s/dep"]);
    let mut with = img.clone();
    with.extend(["--declared", "d.decl"]);
    f.write("t.txt", "relocate old => :: fresh\n");
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let (out, report) = f.verify_report(&plan, &with);
    assert_verdict(&out, &report, "not_verified");
    let mut found = groups(&report);
    found.sort();
    assert_eq!(
        found,
        [
            ("added".to_owned(), "fresh::<using_directive other>".to_owned()),
            ("added".to_owned(), "old (the owned part of fresh)".to_owned()),
            ("removed".to_owned(), "fresh::<using_directive other>".to_owned()),
        ],
        "{out:?}"
    );
    f.write(
        "t.txt",
        "relocate old => :: fresh\ncreated old (the owned part of fresh)\nremoved fresh::<using_directive other>\ncreated fresh::<using_directive other>\n",
    );
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert!(out.stdout.contains("created 2\nremoved 1\n"), "{out:?}");
    let (out, report) = f.verify_report(&plan, &with);
    assert_verdict(&out, &report, "verified");
    assert_eq!(out.value("agreement"), Some("rules 1 stale 0 unused 0"), "{out:?}");
    // WP-220 fix round 2 (§2.3): `kept` names a pre-image unit, and the
    // view unit is the post-image's under the rules: `no unit` (with no
    // `placed` hint: the post-images with no rule have no view unit);
    // `placed` takes the name and refuses it (a namespace's unit is not
    // kept: its members are named).
    f.write("t.txt", "relocate old => :: fresh\nkept old (the owned part of fresh)\n");
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(out.stderr.contains("t.txt:2: no unit: "), "{out:?}");
    f.write("t.txt", "relocate old => :: fresh\nplaced old (the owned part of fresh)\n");
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(out.stderr.contains("t.txt:2: refused: "), "{out:?}");
    assert!(out.stderr.contains("a namespace is not kept"), "{out:?}");
}

// WP-140 review F3: an empty owned `namespace old {}` moved to `namespace
// fresh {}`, which the dependency opens, holds nothing: `fresh` has no
// owned view, and the pre-image's `old` has no partner (`removed old`, a
// stated limit, `spec/verify.md` "Open questions"). It is declared as a
// removal, which verifies.
#[test]
fn wp140_empty_opening_moved_is_a_declared_removal() {
    let f = Fixture::new("wp140-empty-opening");
    f.both("dep/d.h", "namespace fresh { struct D {}; }\n");
    let pre = "#include \"dep/d.h\"\nnamespace old { }\nint u0() { return sizeof(fresh::D); }\n";
    f.write("s/u0.cpp", pre);
    f.write("post/u0.cpp", &pre.replace("namespace old", "namespace fresh"));
    f.db(&["u0.cpp"]);
    let plan = f.parse();
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut extra = img.clone();
    extra.extend(["--owned", "s", "--readonly", "s/dep"]);
    let mut with = img.clone();
    with.extend(["--declared", "d.decl"]);
    f.write("t.txt", "relocate old => :: fresh\n");
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let (out, report) = f.verify_report(&plan, &with);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(groups(&report), [("removed".to_owned(), "old".to_owned())], "{out:?}");
    f.write("t.txt", "relocate old => :: fresh\nremoved old\n");
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let (out, report) = f.verify_report(&plan, &with);
    assert_verdict(&out, &report, "verified");
}

// WP-111 (WP-053 review F2): an `--owned` entry that covers no file a
// selected pre-image read (here the post tree) is a warning, the status
// unchanged; one that covers a file is not.
#[test]
fn s8_8_declare_owned_entry_that_covers_nothing() {
    let f = two_units("owned-nothing");
    let plan = f.parse();
    relocate_in_post(&f);
    f.write("t.txt", "relocate old => :: fresh\n");
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut extra = img.clone();
    extra.extend(["--owned", "post"]);
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(
        out.stderr,
        format!(
            "slip: warning: declare: --owned {} covers no file the selected observers' pre-images read\n",
            Fixture::text(&f.path("post"))
        )
    );
    let mut extra = img.clone();
    extra.extend(["--owned", "s", "--owned", "post"]);
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.stderr_lines().len(), 1, "{out:?}");
    let mut extra = img.clone();
    extra.extend(["--owned", "s"]);
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!((out.code(), out.stderr.as_str()), (Some(0), ""), "{out:?}");
}

// WP-111, "Added after the reviews of WP-069 and WP-110": `declare` decides
// a dependency entity by the real path of its file. The header is in
// `dep`, reached through the link `s/inc -> dep`: read-only given by its
// real path (`--readonly s/dep`) and given through the link (`--readonly
// s/inc`, made the real path), `relocate` of a struct in it is
// `DependencyEntity`; with no `--readonly`, accepted.
#[test]
fn s2_3_dependency_entity_through_a_link_each_way() {
    let f = Fixture::new("dep-link");
    f.both("dep/a.h", HEADER);
    std::os::unix::fs::symlink("dep", f.path("s/inc")).unwrap();
    let unit = |t: &str| t.replace("\"a.h\"", "\"inc/a.h\"");
    f.both("u0.cpp", &unit(U0));
    f.both("u1.cpp", &unit(U1));
    f.db(&["u0.cpp", "u1.cpp"]);
    let plan = f.parse();
    f.write("t.txt", "relocate old::S => old :: S2\n");
    for readonly in ["s/dep", "s/inc"] {
        let line = line_error(
            &f,
            &plan,
            "relocate old::S => old :: S2\n",
            &["--owned", "s", "--readonly", readonly],
        );
        assert!(
            line.starts_with("slip: t.txt:1: dependency entity: `old::S`"),
            "{readonly}: {line}"
        );
    }
    let out = declare(&f, &plan, "t.txt", &["--owned", "s"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
}

// spec/verify.md §2.3 "created": resolved in the post-images walked under
// the file's rules WITH the run's files. A function added in the
// relocated namespace has the mapped key (`old::k()`) only when its file
// is owned; the exemption then holds at the job and both observers
// verify. Walked with every file read-only, the key would be
// `fresh::k()`'s and `u0` would mismatch (an added unit).
#[test]
fn s2_2_created_resolved_under_the_rules_and_files() {
    let f = two_units("created-rules");
    let plan = f.parse();
    relocate_in_post(&f);
    let u0 = U0.replace("old::", "fresh::");
    f.write("post/u0.cpp", &format!("{u0}namespace fresh {{ int k() {{ return 0; }} }}\n"));
    f.write("t.txt", "relocate old => :: fresh\ncreated fresh::k()\n");
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut extra = img.clone();
    extra.extend(["--owned", "s"]);
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(out.value("created"), Some("1"));
    let mut with = img.clone();
    with.extend(["--declared", "d.decl"]);
    f.verify(&plan, &with);
    for (o, main) in &f.observers(&plan) {
        let v = f.shard(&plan, "verify", 0, o).0.verdict.unwrap();
        assert_eq!(v.kind, VerdictKind::Verified, "{main}: {:?}", v.findings);
    }
}

// spec/verify.md §2.1: ownership is of real paths. The header is reached
// through `inc`, a symbolic link under the owned root to `dep`, which is
// read-only: the header is read-only (decided by its real path, not by the
// path the front end spells), the rule matches nothing there, and the
// observers mismatch; with `dep` owned, verified.
#[test]
fn s2_1_read_only_file_through_a_link_under_the_owned_root() {
    let f = Fixture::new("link-readonly");
    f.both("dep/a.h", HEADER);
    for tree in ["s", "post"] {
        std::os::unix::fs::symlink("dep", f.path(&format!("{tree}/inc"))).unwrap();
    }
    let unit = |t: &str| t.replace("\"a.h\"", "\"inc/a.h\"");
    f.both("u0.cpp", &unit(U0));
    f.both("u1.cpp", &unit(U1));
    f.db(&["u0.cpp", "u1.cpp"]);
    let plan = f.parse();
    f.write("post/dep/a.h", &HEADER.replace("namespace old", "namespace fresh"));
    f.write("post/u0.cpp", &unit(U0).replace("old::", "fresh::"));
    f.write("post/u1.cpp", &unit(U1).replace("old::", "fresh::"));
    f.write("t.txt", "relocate old => :: fresh\n");
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let observers = f.observers(&plan);
    for (readonly, want) in [(true, VerdictKind::Mismatch), (false, VerdictKind::Verified)] {
        let mut extra = img.clone();
        extra.extend(["--owned", "s"]);
        if readonly {
            extra.extend(["--readonly", "s/dep"]);
        }
        let out = declare(&f, &plan, "t.txt", &extra);
        assert_eq!(out.code(), Some(0), "{out:?}");
        let mut with = img.clone();
        with.extend(["--declared", "d.decl"]);
        f.verify(&plan, &with);
        for (o, main) in &observers {
            let v = f.shard(&plan, "verify", 0, o).0.verdict.unwrap();
            assert_eq!(v.kind, want, "readonly {readonly}, {main}: {:?}", v.findings);
        }
    }
}

// spec/verify.md §5.3 G6 (review F1), through `slip declare` and `slip
// verify`: the dependency reached through the link `s/inc -> dep`, which
// the post tree has as a real directory, its namespace relocated too.
// `declare --owned s --readonly s/inc` writes `dep` read-only; the verify
// job refuses the image (`unverifiable`, with the reason) instead of
// taking `post/inc/d.h` for an owned file. A `created` line makes
// `declare` parse the post-image under the rule: the same guard, an input
// error.
#[test]
fn g6_link_in_subject_directory_in_post_end_to_end() {
    const DEP: &str = "#pragma once\nnamespace old {\nstruct D { int a; };\n}\n";
    const MAIN: &str = "#include \"a.h\"\n#include \"inc/d.h\"\nint f0(old::S *s, old::D *d) { return old::g(s) + d->a; }\n";
    let f = Fixture::new("g6");
    f.write("s/a.h", HEADER);
    f.write("s/dep/d.h", DEP);
    std::os::unix::fs::symlink("dep", f.path("s/inc")).unwrap();
    f.write("s/u0.cpp", MAIN);
    f.db(&["u0.cpp"]);
    let plan = f.parse();
    f.write("post/a.h", &HEADER.replace("namespace old", "namespace fresh"));
    f.write("post/inc/d.h", &DEP.replace("namespace old", "namespace fresh"));
    f.write("post/u0.cpp", &MAIN.replace("old::", "fresh::"));
    f.write("t.txt", "relocate old => :: fresh\n");
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut extra = img.clone();
    extra.extend(["--owned", "s", "--readonly", "s/inc"]);
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let d = Declared::from_bytes(&std::fs::read(f.path("d.decl")).unwrap()).unwrap();
    assert_eq!(d.files().unwrap().readonly, [real_path(&f, "s/dep")]);
    let reason = format!(
        "post-image: {} stands for {}, which the subject reaches through the link {}",
        Fixture::text(&f.path("post/inc/d.h")),
        Fixture::text(&f.path("s/inc/d.h")),
        Fixture::text(&f.path("s/inc"))
    );
    let mut with = img.clone();
    with.extend(["--declared", "d.decl"]);
    let (out, report) = f.verify_report(&plan, &with);
    for (o, main) in &f.observers(&plan) {
        let v = f.shard(&plan, "verify", 0, o).0.verdict.unwrap();
        assert_eq!(
            (v.kind, v.reason.as_str()),
            (VerdictKind::Unverifiable, reason.as_str()),
            "{main}"
        );
    }
    assert_eq!(states(&report), [0, 0, 0, 0, 1, 0, 0], "{out:?}");

    f.write("t.txt", "relocate old => :: fresh\ncreated fresh::D\n");
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(3), "{out:?}");
    assert_eq!(
        out.stderr,
        format!("slip: declare: {}: {reason}\n", Fixture::text(&f.path("s/u0.cpp")))
    );
}

// G6 (iii) through the executable (the review's G6-F1 and G6-F2): the
// post tree at `b/post`, a level below the subject `s`; `../ext` from each
// is another directory, whose `k.h` defines another macro. Through a link
// `inc -> ../ext` in both trees, then by `#include "../ext/k.h"`: each
// shard `unverifiable`, the run `incomplete` (status 4), and `slip
// declare` refuses the post-image it parses for a `created` line (status
// 3).
#[test]
fn g6_route_leaving_the_root_end_to_end() {
    for (n, include) in [(0, "inc/k.h"), (1, "../ext/k.h")] {
        let f = Fixture::new(&format!("g6-leave-{n}"));
        let main = format!("#include \"{include}\"\nnamespace old {{ int f() {{ return K; }} }}\n");
        f.write("ext/k.h", "#pragma once\n#define K 1\n");
        f.write("b/ext/k.h", "#pragma once\n#define K 1\n#define K2 1\n");
        f.write("s/u0.cpp", &main);
        f.write("b/post/u0.cpp", &main.replace("return K;", "return K2;").replace("old", "fresh"));
        if n == 0 {
            std::os::unix::fs::symlink("../ext", f.path("s/inc")).unwrap();
            std::os::unix::fs::symlink("../ext", f.path("b/post/inc")).unwrap();
        }
        f.db(&["u0.cpp"]);
        let plan = f.parse();
        let img = ["--root", "s", "--post", "b/post"];
        let reason = format!(
            "post-image: looks for {include} in ., which leaves the post root: {} here, {} from \
             the subject",
            Fixture::text(&f.path("b/ext/k.h")),
            Fixture::text(&f.path("ext/k.h"))
        );
        let (out, report) = f.verify_report(&plan, &img);
        assert_eq!(out.code(), Some(4), "{out:?}");
        assert_eq!(out.last_line(), "verdict incomplete", "{out:?}");
        assert_eq!(states(&report), [0, 0, 0, 0, 1, 0, 0], "{out:?}");
        for (o, main) in &f.observers(&plan) {
            let v = f.shard(&plan, "verify", 0, o).0.verdict.unwrap();
            assert_eq!(
                (v.kind, v.reason.as_str()),
                (VerdictKind::Unverifiable, reason.as_str()),
                "{main}"
            );
        }
        // A `created` line: the post-image parsed under the rules.
        f.write("t.txt", "relocate old => :: fresh\ncreated fresh::f\n");
        let mut extra = img.to_vec();
        extra.extend(["--owned", "s"]);
        let out = declare(&f, &plan, "t.txt", &extra);
        assert_eq!(out.code(), Some(3), "{out:?}");
        assert_eq!(
            out.stderr,
            format!("slip: declare: {}: {reason}\n", Fixture::text(&f.path("s/u0.cpp")))
        );
    }
}

// WP-121 item 5 through the executable: `slip declare` + `slip verify`.

/// A fixture of `files` (the same in both trees), parsed, with `post`
/// written over the post tree, and the declared file of `text` (`--owned
/// s`) at `d.decl`: the plan and the image's words.
fn declared_run(
    name: &str,
    files: &[(&str, &str)],
    post: &[(&str, String)],
    text: &str,
) -> (Fixture, String) {
    let f = Fixture::new(name);
    for (rel, t) in files {
        f.both(rel, t);
    }
    let mains: Vec<&str> = files
        .iter()
        .map(|(r, _)| *r)
        .filter(|r| Path::new(r).extension() == Some("cpp".as_ref()))
        .collect();
    f.db(&mains);
    let plan = f.parse();
    for (rel, t) in post {
        f.write(&format!("post/{rel}"), t);
    }
    f.write("t.txt", text);
    let mut s = Vec::new();
    let mut extra = image(&f, &mut s);
    extra.extend(["--owned", "s"]);
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    (f, plan)
}

/// `slip verify --declared d.decl` over the fixture's image.
fn verify_declared(f: &Fixture, plan: &str) -> (Out, Value) {
    let mut s = Vec::new();
    let mut args = image(f, &mut s);
    args.extend(["--declared", "d.decl"]);
    f.verify_report(plan, &args)
}

// spec/verify.md §9.2, §9.3, spec/exec.md §8.7 (WP-121 item 5): a
// namespace relocation over two observers sharing a header: both
// `verified`, the run verified (status 0). WP-111: neither observer is
// stale for the rule (§9.2 "Stale for a namespace rule": every owned
// member of `old` moved, none is kept) and no line says it is not checked
// (until WP-111 the rule was listed `unchecked`, the verdict unchanged).
// The wrong edit beside it (one value changed in `u1`): that observer
// `mismatch`, the run not verified (status 1).
#[test]
fn s9_3_relocation_declared_and_verified() {
    const H: &str = "namespace old { struct S { int x; }; inline int f(S s) { return s.x; } }\n";
    const U0: &str = "#include \"a.h\"\nint u0() { old::S s{1}; return f(s); }\n";
    const U1: &str = "#include \"a.h\"\nint u1() { return old::f(old::S{2}); }\n";
    for wrong in [false, true] {
        let fresh = |s: &str| s.replace("old", "fresh");
        let u1 = if wrong { fresh(U1).replace("S{2}", "S{3}") } else { fresh(U1) };
        let (f, plan) = declared_run(
            &format!("reloc-{wrong}"),
            &[("a.h", H), ("u0.cpp", U0), ("u1.cpp", U1)],
            &[("a.h", fresh(H)), ("u0.cpp", fresh(U0)), ("u1.cpp", u1)],
            "relocate old => :: fresh\n",
        );
        let (out, report) = verify_declared(&f, &plan);
        if wrong {
            assert_verdict(&out, &report, "not_verified");
            assert_eq!(states(&report), [1, 0, 1, 0, 0, 0, 0], "{out:?}");
        } else {
            assert_verdict(&out, &report, "verified");
            assert_eq!(states(&report), [2, 0, 0, 0, 0, 0, 0], "{out:?}");
        }
        assert_eq!(out.value("agreement"), Some("rules 1 stale 0 unused 0"));
        assert!(!out.stdout.contains("not checked"), "{out:?}");
    }
}

// spec/verify.md §9.2 (WP-121 item 5): a rename (`relocate S => :: T`, a
// rule of kind `class`) over two observers, `u1` declaring its own `S`
// and not edited: each observer `verified`, `u1` stale for the rule
// ("A stale observer is one finding of the run"), the run not verified
// (status 1). The wrong edit beside it: `u0` `mismatch`.
#[test]
fn s9_2_rename_declared_with_a_stale_observer() {
    const U0: &str = "#include \"a.h\"\nint u0() { S s{1}; return s.x; }\n";
    const U1: &str = "struct S { int y; };\nint u1() { S s{2}; return s.y; }\n";
    for wrong in [false, true] {
        let u0 = U0.replace("S s", "T s");
        let u0 = if wrong { u0.replace("{1}", "{3}") } else { u0 };
        let (f, plan) = declared_run(
            &format!("rename-{wrong}"),
            &[("a.h", "struct S { int x; };\n"), ("u0.cpp", U0), ("u1.cpp", U1)],
            &[("a.h", "struct T { int x; };\n".to_owned()), ("u0.cpp", u0)],
            "relocate S => :: T\n",
        );
        let (out, report) = verify_declared(&f, &plan);
        assert_verdict(&out, &report, "not_verified");
        let want = if wrong { [1, 0, 1, 0, 0, 0, 0] } else { [2, 0, 0, 0, 0, 0, 0] };
        assert_eq!(states(&report), want, "{out:?}");
        assert_eq!(out.value("agreement"), Some("rules 1 stale 1 unused 0"));
        let u1 = Fixture::text(&f.path("s/u1.cpp"));
        assert!(
            out.stdout.contains(&format!("\nstale rule 0 direct 1 kept_via 0 {u1}\n")),
            "{out:?}"
        );
        // WP-114 item 3: the report's member (§9.4), the pair's observer
        // the one of `u1`.
        let stale = get(&report, "agreement.stale").as_array().unwrap();
        assert_eq!(stale.len(), 1, "{out:?}");
        let o1 = f.observers(&plan).into_iter().find(|(_, m)| m.ends_with("u1.cpp")).unwrap().0;
        // WP-220 fix round 2: the pair names the entity its `direct` count
        // stands for, `S` left under its old name, keyed.
        let pair = json::write_compact(&stale[0]).unwrap();
        let head = format!(
            r#"{{"rule":0,"observer":"{o1}","main":"{u1}","direct":1,"kept_via":0,"entities":[{{"how":"direct","key":""#
        );
        assert!(pair.starts_with(&head), "{pair}");
        assert!(pair.ends_with(r#"","keyed":true,"name":"S"}],"entities_more":0}"#), "{pair}");
        let key = &pair[head.len()..head.len() + 16];
        assert!(out.stdout.contains(&format!("\n  left {key} S\n")), "{out:?}");
        assert_eq!(json::write_compact(get(&report, "agreement.unused")).unwrap(), "[]");
    }
}

// spec/verify.md §9.2, §9.4 (WP-114 item 3): a rule no observer of the
// run uses, through `slip verify` with a tree. The edit renames `S` to `T`
// by hand (`u0`); the declared file also renames `G`, which only `u1`
// declares, and the run selects `u0` alone (`--only`; `slip declare`
// refuses a name no pre-image has): `u0` `verified`, the run verified (an
// unused rule changes no verdict, status 0), the report's `agreement`
// lists `G`'s rule unused (rule 0: a table is sorted by the post-image's
// key, `H` before `T`), and the text says `unused rule 0`.
#[test]
fn s9_2_unused_rule_declared() {
    const U0: &str = "#include \"a.h\"\nint u0() { S s{1}; return s.x; }\n";
    const U1: &str = "struct G { int y; };\nint u1() { G g{2}; return g.y; }\n";
    let (f, plan) = declared_run(
        "unused-rule",
        &[("a.h", "struct S { int x; };\n"), ("u0.cpp", U0), ("u1.cpp", U1)],
        &[("a.h", "struct T { int x; };\n".to_owned()), ("u0.cpp", U0.replace("S s", "T s"))],
        "relocate S => :: T\nrelocate G => :: H\n",
    );
    let declared = Declared::from_bytes(&std::fs::read(f.path("d.decl")).unwrap()).unwrap();
    let names: Vec<&slip_model::keys::Name> =
        declared.rules().rules().iter().map(|r| &r.name).collect();
    assert_eq!(
        names,
        [
            &slip_model::keys::Name::Identifier(b"H".to_vec()),
            &slip_model::keys::Name::Identifier(b"T".to_vec())
        ]
    );
    let mut s = Vec::new();
    let mut args = image(&f, &mut s);
    args.extend(["--declared", "d.decl", "--only", "u0.cpp"]);
    let (out, report) = f.verify_report(&plan, &args);
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0], "{out:?}");
    assert_eq!(out.value("agreement"), Some("rules 2 stale 0 unused 1"));
    assert!(out.stdout.contains("\nunused rule 0\n"), "{out:?}");
    assert!(!out.stdout.contains("\nstale rule"), "{out:?}");
    let agreement = get(&report, "agreement");
    assert_eq!(json::write_compact(agreement).unwrap(), r#"{"rules":2,"stale":[],"unused":[0]}"#);
    assert_eq!(out.stderr, "", "{out:?}");
}

// ----- units (spec/exec.md §8.9) ------------------------------------------------------

fn units(f: &Fixture, plan: &str, extra: &[&str]) -> Out {
    let mut args = vec!["units", "--plan", plan, "--store", "store"];
    args.extend(extra);
    let out = f.slip(&args);
    assert_eq!(out.code(), Some(0), "{out:?}");
    out
}

/// The `(kind, class, flags, name)` of each line, checking the key's form.
fn unit_lines(out: &Out) -> Vec<(String, String, String, String)> {
    out.stdout
        .lines()
        .map(|l| {
            let mut w = l.splitn(5, ' ');
            let key = w.next().unwrap();
            assert!(key.len() == 16 && key.bytes().all(|b| b.is_ascii_hexdigit()), "{l}");
            let mut next = || w.next().unwrap_or_else(|| panic!("{l}")).to_owned();
            (next(), next(), next(), next())
        })
        .collect()
}

// §8.9: the pre-image's records, sorted by name, once for the two
// observers that share a header; with `--post-image`, the post-image's;
// `--match` (any of several); the flags.
#[test]
fn s8_9_units() {
    let f = two_units("units");
    let plan = f.parse();
    relocate_in_post(&f);
    let pre = unit_lines(&units(&f, &plan, &[]));
    let names: Vec<&str> = pre.iter().map(|l| l.3.as_str()).collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted, "sorted by name");
    for n in ["old::S", "old::g(old::S *)", "h(int)", "h(char)", "f0(old::S *)", "f1()"] {
        assert_eq!(names.iter().filter(|x| **x == n).count(), 1, "{n} once: {names:?}");
    }
    assert!(
        pre.contains(&("class".into(), "declared".into(), "-".into(), "old::S".into())),
        "{pre:?}"
    );
    assert!(pre.contains(&("namespace".into(), "tu".into(), "-".into(), "old".into())), "{pre:?}");
    assert!(!names.iter().any(|n| n.starts_with("fresh")));

    let mut s = Vec::new();
    let mut args = image(&f, &mut s);
    args.push("--post-image");
    let post = unit_lines(&units(&f, &plan, &args));
    assert!(post.iter().any(|l| l.3 == "fresh::S") && !post.iter().any(|l| l.3.starts_with("old")));
    // Without the image, `--post-image` is the subject as it is.
    let same = unit_lines(&units(&f, &plan, &["--post-image"]));
    assert_eq!(same, pre);

    let m = unit_lines(&units(&f, &plan, &["--match", "h(", "--match", "::S"]));
    let names: Vec<&str> = m.iter().map(|l| l.3.as_str()).collect();
    assert_eq!(
        names,
        ["f0(old::S *)", "h(char)", "h(int)", "old::S", "old::S::v", "old::g(old::S *)"]
    );
    let only = unit_lines(&units(&f, &plan, &["--only", "u1.cpp", "--match", "f"]));
    assert_eq!(only.iter().map(|l| l.3.as_str()).collect::<Vec<_>>(), ["f1()"]);
}

// §8.9 `<flags>`: `i` for an indeterminate unit (a function whose body
// declares a variable-length array, an extension the walk does not digest:
// `f6(int)` below; any construct the walk leaves indeterminate will do, and
// this one changes when the walk digests it); `-` for one it determines;
// the warning of §8.8 for an observer that does not parse, status 0.
#[test]
fn s8_9_units_flags_and_warning() {
    let f = Fixture::new("units-flags");
    f.both("u0.cpp", "int f0() { return 1; }\nint f6(int n) { int a[n]; return sizeof(a); }\n");
    f.both("u1.cpp", "int f1() { return +; }\n");
    f.db(&["u0.cpp", "u1.cpp"]);
    let plan = f.parse();
    let out = units(&f, &plan, &[]);
    let u1 = Fixture::text(&f.path("s/u1.cpp"));
    assert_eq!(out.stderr, format!("slip: warning: units: {u1}: the pre-image is diagnosed\n"));
    let lines = unit_lines(&out);
    let flags = |name: &str| {
        let l = lines.iter().find(|l| l.3 == name).unwrap_or_else(|| panic!("{lines:?}"));
        (l.0.clone(), l.1.clone(), l.2.clone())
    };
    assert_eq!(flags("f6(int)"), ("function".into(), "declared".into(), "i".into()));
    assert_eq!(flags("f0()"), ("function".into(), "declared".into(), "-".into()));
}

// ----- goldens -------------------------------------------------------------------

/// `text` with the fixture's root as `<root>`, every run of 64 hexadecimal
/// digits as `<id>` and of 16 as `<key>`, runs of 15 or more decimal
/// digits (times) as `<ns>`, and the values of `wall` and `peak_rss`
/// masked.
fn mask(text: &str, root: &Path) -> String {
    let text = text.replace(root.to_str().unwrap(), "<root>");
    let mut out = String::new();
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        let hex = run.bytes().all(|b| b.is_ascii_hexdigit());
        let digits = run.bytes().all(|b| b.is_ascii_digit());
        match run.len() {
            64 if hex => out.push_str("<id>"),
            16 if hex => out.push_str("<key>"),
            n if n >= 15 && digits => out.push_str("<ns>"),
            _ => out.push_str(run),
        }
        run.clear();
    };
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out.lines()
        .map(|l| {
            if l.starts_with("wall ") {
                "wall <s>".to_owned()
            } else if l.starts_with("peak_rss ") {
                // Which observer peaked is the machine's.
                "peak_rss <n> <main>".to_owned()
            } else {
                l.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

fn golden(name: &str, actual: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/verify").join(name);
    if std::env::var_os("SLIP_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e} (SLIP_BLESS=1 writes it)", path.display()));
    assert_eq!(actual, expected, "{name} differs from its golden; SLIP_BLESS=1 rewrites it");
}

// ----- WP-147 item 1: one spelling per file ----------------------------------------

/// `spec/edits.md` §2.1, `spec/verify.md` §2.1 (`spec/landed/edits/WP-147.md`,
/// row L1): `--readonly` given in another case than the file's directory
/// entry (`s/A.h` for `s/a.h`) on a volume that finds a name in any case
/// makes the same file read-only as its own spelling does: `S`, declared
/// there, is a dependency entity and no rule renames it. Before WP-147
/// `commands::ownership` kept the spelling asked (`<root>/s/A.h`), which
/// covered no path the pre-images read, and `slip declare` wrote the rule
/// (status 0): a read-only file's entity mapped by rule.
#[test]
fn s2_1_readonly_in_another_case_is_read_only() {
    let f = Fixture::new_folding("declare-readonly-case");
    f.both("a.h", "#pragma once\nstruct S { int v; };\n");
    f.both("u0.cpp", "#include \"a.h\"\nint f0() { return S{1}.v; }\n");
    f.db(&["u0.cpp"]);
    // test-scratch: never written: this use reads the volume capability and discards the root.
    if common::folding_volume("s2_1_readonly_in_another_case_is_read_only").is_none() {
        return;
    }
    assert!(std::fs::metadata(f.path("s/A.h")).is_ok(), "the folding root does not fold");
    let plan = f.parse();
    f.write("t.txt", "relocate S => :: S2\n");
    let out = declare(&f, &plan, "t.txt", &["--owned", "s", "--readonly", "s/A.h"]);
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert!(out.stderr.contains("dependency entity: `S`"), "{out:?}");
}

/// `spec/verify.md` §5.1 (row L3): `--root` and `--post` given in another
/// case than on disk name the same trees: an unchanged copy verifies, as
/// with the spellings on disk. (`Image`'s regions are decided by the
/// directories' identity; the subject path of a post-image file is built
/// from the root's bytes.) This passed before WP-147 too: the regions are by
/// identity and the subject paths agree with the pre-image's, so WP-147
/// found no defect here; item 2's normalisation must keep it passing.
#[test]
fn s5_1_roots_in_another_case() {
    let f = two_units_in(Fixture::folding_scratch("roots-case"));
    // test-scratch: never written: this use reads the volume capability and discards the root.
    if common::folding_volume("s5_1_roots_in_another_case").is_none() {
        return;
    }
    assert!(std::fs::metadata(f.path("S")).is_ok(), "the folding root does not fold");
    let plan = f.parse();
    let (s, post) = (Fixture::text(&f.path("S")), Fixture::text(&f.path("POST")));
    let (out, report) = f.verify_report(&plan, &["--root", &s, "--post", &post]);
    assert_verdict(&out, &report, "verified");
}

// spec/harness.md §11.5: this crate's work directories follow the rule.
#[test]
fn s11_5_work_root() {
    common::work_root::assert_work_root();
}

// ----- WP-151: the image's roots (L3) and the declared files (T1) ------------------

/// `spec/verify.md` §5.1, `spec/edits.md` §2.1 (WP-151 item 2, row L3):
/// `--root` and `--post` given in another case than on disk verify, and
/// the report names the roots as the disk spells them (`image.rs`
/// `real_dir` through `slip_spelling::real_path`). On the folding root.
#[test]
fn s5_1_report_names_the_roots_as_on_disk() {
    let f = two_units_in(Fixture::folding_scratch("roots-case-report"));
    // test-scratch: never written: this use reads the volume capability and discards the root.
    if common::folding_volume("s5_1_report_names_the_roots_as_on_disk").is_none() {
        return;
    }
    assert!(std::fs::metadata(f.path("S")).is_ok(), "the folding root does not fold");
    let plan = f.parse();
    let (s, post) = (Fixture::text(&f.path("S")), Fixture::text(&f.path("POST")));
    let (out, report) = f.verify_report(&plan, &["--root", &s, "--post", &post]);
    assert_verdict(&out, &report, "verified");
    let image = get(&report, "image").as_array().expect("`image` is an array");
    assert_eq!(image.len(), 1, "{out:?}");
    assert_eq!(str_at(&image[0], "subject"), Fixture::text(&f.path("s")), "{out:?}");
    assert_eq!(str_at(&image[0], "post"), Fixture::text(&f.path("post")), "{out:?}");
}

/// `spec/exec.md` §8.4, `spec/verify.md` §5.1 (WP-151 item 2): a job's
/// tree roots must each be the real path of a directory, spelled on disk;
/// roots in another case are refused as a root that is not a real path
/// is (`Image::from_post`). The control: the roots as on disk pass. On the
/// folding root.
#[test]
fn s5_1_a_job_whose_roots_are_in_another_case_is_refused() {
    let f = two_units_in(Fixture::folding_scratch("job-roots-case"));
    // test-scratch: never written: this use reads the volume capability and discards the root.
    if common::folding_volume("s5_1_a_job_whose_roots_are_in_another_case_is_refused").is_none() {
        return;
    }
    assert!(std::fs::metadata(f.path("S")).is_ok(), "the folding root does not fold");
    let store = Store::open(&f.path("store"), Access::Shared).unwrap();
    let bytes = |p: PathBuf| p.as_os_str().as_encoded_bytes().to_vec();
    let tree = |s: &str, p: &str| PostImage::Tree(vec![(bytes(f.path(s)), bytes(f.path(p)))]);
    assert!(Image::from_post(&store, &tree("s", "post")).is_ok());
    for (s, p, bad) in [("S", "post", "S"), ("s", "POST", "POST")] {
        let e = Image::from_post(&store, &tree(s, p)).unwrap_err();
        assert_eq!(
            e,
            format!("image: {} is not the real path of a directory", Fixture::text(&f.path(bad)))
        );
    }
}

/// `spec/edits.md` §2.1, `spec/verify.md` §2.1 (WP-151 item 1, row T1):
/// a `DECL`'s `files` given to `slip verify --declared` must each exist
/// and be spelled on disk; otherwise status 3 naming the entry (and its
/// spelling on disk), before the file is published or any job runs. An
/// entry that does not exist is refused, never passed. The control: the
/// entries as on disk verify. The other spellings need a volume that
/// folds (the folding root); the missing entry is refused on any volume.
#[test]
fn s2_1_declared_files_spelled_on_disk() {
    use slip_model::keys::{KeyKind, Name, Parent, Rule};
    let f = two_units_in(Fixture::folding_scratch("declared-files-spelling"));
    f.both("dep/x.h", "int x;\n");
    f.both("caf\u{e9}/y.h", "int y;\n");
    let plan = f.parse();
    let path = |rel: &str| f.path("s").join(rel).as_os_str().as_encoded_bytes().to_vec();
    // One entry, read-only.
    let decl = |entry: Vec<u8>| {
        let owned = vec![f.path("s").as_os_str().as_encoded_bytes().to_vec()];
        let files = Ownership { owned, readonly: vec![entry] };
        // A declaration with files has a rule (`DECL`'s invariant): one of
        // a namespace no unit has.
        let id = |s: &str| Name::Identifier(s.as_bytes().to_vec());
        let rule = Rule {
            parent: Parent::Root,
            kind: KeyKind::Namespace,
            name: id("wp151_absent"),
            disc: None,
            to_parent: Parent::Root,
            to_name: id("wp151_other"),
        };
        let d = Declared::new(vec![rule], vec![], vec![], vec![]).unwrap().with_files(Some(files));
        std::fs::write(f.path("d.decl"), d.to_bytes()).unwrap();
    };
    let published = || std::fs::read_dir(f.path("store/declared")).map_or(0, Iterator::count);
    let mut s = Vec::new();
    let mut args = image(&f, &mut s);
    args.extend(["--declared", "d.decl"]);
    let lossy = |b: Vec<u8>| String::from_utf8(b).unwrap();

    decl(path("dep"));
    let (out, report) = f.verify_report(&plan, &args);
    assert_verdict(&out, &report, "verified");

    let before = published();
    decl(path("nope"));
    let out = f.verify(&plan, &args);
    assert_eq!(out.code(), Some(3), "{out:?}");
    let line = format!(
        "slip: d.decl: ownership: the readonly entry {} does not exist",
        lossy(path("nope"))
    );
    assert_eq!(out.stderr_lines(), [line.as_str()], "{out:?}");
    assert_eq!(published(), before, "nothing published");

    // test-scratch: never written: this use reads the volume capability and discards the root.
    if common::folding_volume("s2_1_declared_files_spelled_on_disk").is_none() {
        return;
    }
    assert!(std::fs::metadata(f.path("s/DEP")).is_ok(), "the folding root does not fold");
    for (asked, disk) in [("DEP", "dep"), ("cafe\u{301}", "caf\u{e9}")] {
        decl(path(asked));
        let out = f.verify(&plan, &args);
        assert_eq!(out.code(), Some(3), "{out:?}");
        let line = format!(
            "slip: d.decl: ownership: the readonly entry {} is not spelled as on disk ({})",
            lossy(path(asked)),
            lossy(path(disk))
        );
        assert_eq!(out.stderr_lines(), [line.as_str()], "{out:?}");
        assert_eq!(published(), before, "nothing published");
    }
}

// WP-173 fix round 1 (item 1): `tool_kiln` carries the pinned Kiln commit
// (`MAJOR.MINOR.PATCH+<9-hex-pin>`), so plans from another Kiln pin have a
// different plan id, and `slip verify` (and the other Kiln-running commands)
// refuse both an old-pin plan and an old-pin map run record, naming BOTH pins.
#[test]
fn wp173_old_kiln_pin_plan_and_map_run_are_refused() {
    use slip_model::Phase;

    let f = two_units("old-kiln-pin");
    let cur_plan_hex = f.parse();
    let cur_plan_id = Digest::from_hex(&cur_plan_hex).unwrap();
    let cur_plan = f.plan(&cur_plan_hex);
    let cur_kiln = slip_kiln::kiln_version();
    let cur_pin = slip_kiln::kiln_pin();
    assert_eq!(cur_plan.tool_kiln, cur_kiln);
    assert!(cur_kiln.ends_with(&format!("+{cur_pin}")), "unexpected tool_kiln {cur_kiln:?}");

    // Control: current-pin plan + current-pin map run verifies cleanly.
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let (ok_out, ok_report) = f.verify_report(&cur_plan_hex, &img);
    assert_verdict(&ok_out, &ok_report, "verified");

    // Read the real map run record and shards produced at the current pin.
    let store = Store::open(&f.path("store"), Access::Shared).unwrap();
    let real_map_bytes = store.latest_run(&cur_plan_id, Phase::Map).unwrap().unwrap();
    let real_map_run = RunRecord::from_bytes(&real_map_bytes).unwrap();
    assert_eq!(real_map_run.run.tool_kiln, cur_kiln);
    let real_shards: Vec<(Digest, Vec<u8>)> = cur_plan
        .observers
        .iter()
        .map(|o| (o.id, store.read_shard(&cur_plan_id, Phase::Map, 0, &o.id).unwrap().unwrap()))
        .collect();

    // Case 1: plans made at another Kiln pin (both pinned `1.3.0+60fb5ab9d`
    // and pre-FR1 unpinned `1.3.0`), complete with their own map run record
    // and map shards in the store.
    for old_kiln in ["1.3.0+60fb5ab9d", "1.3.0"] {
        let mut old_plan = cur_plan.clone();
        old_plan.tool_kiln = old_kiln.to_owned();
        let old_plan_id = store.publish_plan(&old_plan.to_bytes()).unwrap();
        assert_ne!(
            old_plan_id, cur_plan_id,
            "different tool_kiln ({old_kiln} vs {cur_kiln}) must produce a distinct plan id"
        );
        for (obs_id, bytes) in &real_shards {
            store.publish_shard(&old_plan_id, Phase::Map, 0, obs_id, bytes).unwrap();
        }
        let mut old_run = real_map_run.clone();
        old_run.run.plan = old_plan_id;
        old_run.run.tool_kiln = old_kiln.to_owned();
        store
            .publish_run(
                &old_plan_id,
                Phase::Map,
                0,
                old_run.run.started_unix_ns,
                &old_run.to_bytes(),
            )
            .unwrap();

        let old_plan_hex = old_plan_id.to_string();
        let out = f.verify(&old_plan_hex, &img);
        assert_eq!(out.code(), Some(3), "old plan {old_kiln} must be refused: {out:?}");
        assert!(out.stdout.is_empty(), "{out:?}");
        assert!(
            out.stderr.contains(old_kiln) && out.stderr.contains(cur_kiln),
            "refusal must name both {old_kiln:?} and {cur_kiln:?}: {out:?}"
        );
        assert_eq!(f.verify_runs(&old_plan_hex), 0, "no verify run on refusal");

        // Other Kiln-running commands taking `--plan` also refuse the old plan.
        let parse_out = f.slip(&["parse", "--plan", &old_plan_hex, "--store", "store"]);
        assert_eq!(parse_out.code(), Some(3), "{parse_out:?}");
        assert!(
            parse_out.stderr.contains(old_kiln) && parse_out.stderr.contains(cur_kiln),
            "{parse_out:?}"
        );
        let units_out = f.slip(&["units", "--plan", &old_plan_hex, "--store", "store"]);
        assert_eq!(units_out.code(), Some(3), "{units_out:?}");
        assert!(
            units_out.stderr.contains(old_kiln) && units_out.stderr.contains(cur_kiln),
            "{units_out:?}"
        );
    }

    // Case 2: current-pin plan whose latest map run record in the store was
    // made at an old Kiln pin (`1.3.0+60fb5ab9d`) is ALSO refused by
    // `slip verify`, naming BOTH pins.
    let old_kiln = "1.3.0+60fb5ab9d";
    let mut stale_run = real_map_run.clone();
    stale_run.run.tool_kiln = old_kiln.to_owned();
    stale_run.run.started_unix_ns += 1_000_000;
    store
        .publish_run(
            &cur_plan_id,
            Phase::Map,
            0,
            stale_run.run.started_unix_ns,
            &stale_run.to_bytes(),
        )
        .unwrap();
    drop(store);

    let before_verify_runs = f.verify_runs(&cur_plan_hex);
    let out = f.verify(&cur_plan_hex, &img);
    assert_eq!(out.code(), Some(3), "stale map run must be refused: {out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert!(
        out.stderr.contains(old_kiln) && out.stderr.contains(cur_kiln),
        "refusal must name both {old_kiln:?} and {cur_kiln:?}: {out:?}"
    );
    assert_eq!(f.verify_runs(&cur_plan_hex), before_verify_runs, "no verify run on refusal");
}

// WP-144 (PR 2b) end-to-end CLI loop: `slip declare` with `relocate` +
// `existing` (program-wide, local across header+source, whole namespace)
// writes a DECL v4 container and prints `existing` / `existing_local`
// counts; `slip verify` across all observers reports `verified` with every
// entry matched (`observers 1`), and `slip verify --only s/b.cpp` reports
// the unmatched entries with `observers 0` while still `verified`.
#[test]
fn wp144_declare_existing_and_verify_end_to_end() {
    let f = Fixture::new("wp144-declare-existing");
    f.both(
        "a.h",
        "namespace acme {\n  int x(int);\n  static int helper();\n  namespace newlib { int k(); }\n}\n",
    );
    f.both("dep/d.h", "namespace acme { int dep_fn(int); }\n");
    f.write(
        "s/a.cpp",
        "#include \"a.h\"\n#include \"dep/d.h\"\n\
         namespace acme {\n  int x(int v) { return v + 1; }\n  static int helper() { return 10; }\n  namespace newlib { int k() { return 20; } }\n}\n\
         namespace legacy { int g(int v) { return v + 2; } }\n\
         int use_a() { return acme::x(1) + acme::helper() + acme::newlib::k() + legacy::g(2) + acme::dep_fn(3); }\n",
    );
    f.write(
        "post/a.cpp",
        "#include \"a.h\"\n#include \"dep/d.h\"\n\
         namespace acme {\n  int x(int v) { return v + 1; }\n  static int helper() { return 10; }\n  namespace newlib { int k() { return 20; } }\n  int g(int v) { return v + 2; }\n}\n\
         int use_a() { return acme::x(1) + acme::helper() + acme::newlib::k() + acme::g(2) + acme::dep_fn(3); }\n",
    );
    f.write(
        "s/b.cpp",
        "namespace legacy {\n  static int helper() { return 30; }\n  int m() { return helper(); }\n}\n",
    );
    f.write(
        "post/b.cpp",
        "namespace acme {\n  static int helper() { return 30; }\n  int m() { return helper(); }\n}\n",
    );
    f.db(&["a.cpp", "b.cpp"]);
    let plan = f.parse();
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut extra = img.clone();
    extra.extend(["--owned", "s", "--readonly", "s/dep"]);

    // Errors via CLI: `Refused` on target namespace, `DependencyEntity` on dep_fn.
    let err = line_error(&f, &plan, "relocate legacy => :: acme\nexisting acme\n", &extra);
    assert!(err.contains(":2: refused: "), "{err}");
    let err =
        line_error(&f, &plan, "relocate legacy => :: acme\nexisting acme::dep_fn(int)\n", &extra);
    assert!(err.contains(":2: dependency entity: "), "{err}");

    // Valid declaration: program-wide + whole namespace + multi-file local.
    f.write(
        "t.txt",
        "relocate legacy => :: acme\nexisting acme::x(int)\nexisting acme::helper()\nexisting acme::newlib\n",
    );
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(out.stderr, "");
    assert!(out.stdout.contains("existing 2\nexisting_local 2\n"), "{out:?}");

    let mut with = img.clone();
    with.extend(["--declared", "d.decl"]);
    let (out, report) = f.verify_report(&plan, &with);
    assert_verdict(&out, &report, "verified");
    let ex = report.get("exemptions").unwrap().as_array().unwrap();
    assert_eq!(ex.len(), 4, "{ex:?}");
    for row in ex {
        assert_eq!(row.get("observers").unwrap().as_u64(), Some(1), "{row:?}");
    }
    assert!(!out.stdout.contains("observers 0"), "{out:?}");

    // Selecting only `b.cpp` leaves `a.cpp`'s existing entries unmatched
    // (`observers 0`), reported in text & JSON without changing `verified`.
    let mut only_b = with.clone();
    only_b.extend(["--only", "b.cpp"]);
    let (out, report) = f.verify_report(&plan, &only_b);
    assert_verdict(&out, &report, "verified");
    let ex = report.get("exemptions").unwrap().as_array().unwrap();
    assert_eq!(ex.len(), 4, "{ex:?}");
    for row in ex {
        assert_eq!(row.get("observers").unwrap().as_u64(), Some(0), "{row:?}");
    }
    assert!(out.stdout.contains("exemption existing "), "{out:?}");
    assert!(out.stdout.contains("exemption existing_local "), "{out:?}");
}

// WP-144 (PR 2c, D11): `slip declare` threads `existing` and `existing_local`
// into `post_mapped` when resolving `created` / `kept` lines. A newly created
// function in the target namespace taking an existing program-wide type
// (`acme::T`) or local type (`acme::(anonymous namespace)::L`) must get its
// `created` key with `T` / `L` unmapped so `slip verify` verifies cleanly.
#[test]
fn wp144_declare_existing_threaded_into_post_mapped() {
    let f = Fixture::new("wp144-declare-existing-post-mapped");
    f.write(
        "s/a.cpp",
        "namespace acme {\n\
           struct T {};\n\
           namespace { struct L {}; }\n\
         }\n\
         namespace legacy {\n\
           int g(acme::T) { return 1; }\n\
           namespace { int k() { return 0; } }\n\
         }\n\
         int u() { return legacy::g(acme::T{}) + legacy::k(); }\n",
    );
    f.write(
        "post/a.cpp",
        "namespace acme {\n\
           struct T {};\n\
           int g(T) { return 1; }\n\
           int added_fn(T) { return 2; }\n\
           namespace {\n\
             struct L {};\n\
             int k() { return 0; }\n\
             int added_local(L) { return 3; }\n\
           }\n\
         }\n\
         int u() { return acme::g(acme::T{}) + acme::k(); }\n",
    );
    f.db(&["a.cpp"]);
    let plan = f.parse();
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut extra = img.clone();
    extra.extend(["--owned", "s"]);
    f.write(
        "t.txt",
        "relocate legacy => :: acme\n\
         existing acme::T\n\
         existing acme::(anonymous namespace)::L\n\
         created acme::added_fn(acme::T)\n\
         created acme::(anonymous namespace)::added_local(acme::(anonymous namespace)::L)\n",
    );
    let out = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(out.stderr, "", "{out:?}");
    assert!(out.stdout.contains("created 2\n"), "{out:?}");
    assert!(out.stdout.contains("existing 1\nexisting_local 1\n"), "{out:?}");

    let mut with = img.clone();
    with.extend(["--declared", "d.decl"]);
    let (out, report) = f.verify_report(&plan, &with);
    assert_verdict(&out, &report, "verified");
}

// WP-180 limit (iii) option (c): multi-TU `-j 1` vs `-j 4` determinism on
// `slip verify` with `-D` and `-U` hiding read-only skipped groups across 4 TUs
// (shared and distinct sites), verifying exact summed counter, per-site notes,
// JSON + text identity across worker counts, and absence when none occurs.
#[allow(clippy::too_many_lines, reason = "4-TU -j1 vs -j4 determinism probe")]
#[test]
fn wp180_limit_iii_verify_j1_vs_j4_determinism_and_absence() {
    let f = Fixture::new("wp180-iii-j1-j4");
    f.write("s/own/types.h", "#pragma once\nnamespace old { struct T { int v; }; }\n");
    f.write("post/own/types.h", "#pragma once\nnamespace fresh { struct T { int v; }; }\n");
    f.both(
        "dep/a.h",
        "#ifndef DEP_NO_A\n#include \"../own/types.h\"\nnamespace depns { void fa(old::T*); }\n#endif\n\
         namespace depns { void ok_a(); }\n",
    );
    f.both(
        "dep/b.h",
        "#ifdef DEP_WANT_B\n#include \"../own/types.h\"\nnamespace depns { void fb(old::T*); }\n#endif\n\
         namespace depns { void ok_b(); }\n",
    );
    f.write("s/u0.cpp", "#include \"own/types.h\"\nint u0(old::T* p) { return p->v; }\n");
    f.write("post/u0.cpp", "#include \"own/types.h\"\nint u0(fresh::T* p) { return p->v; }\n");
    f.both("u1.cpp", "#include \"dep/a.h\"\nint u1() { depns::ok_a(); return 1; }\n");
    f.both(
        "u2.cpp",
        "#include \"dep/a.h\"\n#include \"dep/b.h\"\nint u2() { depns::ok_a(); depns::ok_b(); return 2; }\n",
    );
    f.both("u3.cpp", "#include \"dep/b.h\"\nint u3() { depns::ok_b(); return 3; }\n");

    let dir = Fixture::text(&f.path("s"));
    let entries = [
        ("u0.cpp", ""),
        ("u1.cpp", "-DDEP_NO_A=1"),
        ("u2.cpp", "-DDEP_NO_A=1 -DDEP_WANT_B=1 -UDEP_WANT_B"),
        ("u3.cpp", "-DDEP_WANT_B=1 -UDEP_WANT_B"),
    ];
    let mut cdb: Vec<String> = entries
        .iter()
        .map(|(u, flags)| {
            format!(
                "{{\"directory\": \"{dir}\", \"file\": \"{u}\", \"command\": \"clang++ \
                 -std=c++20 {flags} -c {u}\"}}"
            )
        })
        .collect();
    // A compile that the plan leaves out: the skipped includes stay undecided.
    cdb.push(format!(
        "{{\"directory\": \"{dir}\", \"file\": \"left.cpp\", \
         \"arguments\": [\"cl\", \"/c\", \"left.cpp\"]}}"
    ));
    f.write("cdb.json", &format!("[\n{}\n]\n", cdb.join(",\n")));
    let plan = f.parse();

    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut extra = img.clone();
    extra.extend(["--owned", "s", "--readonly", "s/dep"]);
    f.write("t.txt", "relocate old => :: fresh\n");
    let dec = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(dec.code(), Some(0), "{dec:?}");

    let run_j = |jobs: &str, rep_name: &str, round: &str| {
        let mut args = img.clone();
        args.extend(["--declared", "d.decl", "-j", jobs, "--round", round, "--report", rep_name]);
        let mut cmd = vec!["verify", "--plan", &plan, "--store", "store"];
        cmd.extend(args);
        let out = f.slip(&cmd);
        // A skipped include of an owned file is indeterminate: not verified.
        assert_eq!(out.code(), Some(1), "jobs={jobs}: {out:?}");
        assert!(
            out.stdout.contains(
                "ownership pending unsupported ownership/skipped-include-of-owned-file at "
            ),
            "jobs={jobs}: {out:?}"
        );
        let mut rep = json::parse(&std::fs::read(f.path(rep_name)).unwrap()).unwrap();
        // Normalize `run` path and `round` (which differ across runs).
        if let Value::Object(m) = &mut rep {
            m.retain(|(k, _)| k != "run" && k != "round");
        }
        let body: String = out
            .stdout
            .lines()
            .filter(|l| {
                !l.starts_with("round ")
                    && !l.starts_with("wall ")
                    && !l.starts_with("peak_rss ")
                    && !l.starts_with("run ")
                    && !l.starts_with("report ")
            })
            .collect::<Vec<_>>()
            .join("\n");
        (body, rep)
    };

    let (text1, json1) = run_j("1", "rep1.json", "1");
    let (text4, json4) = run_j("4", "rep4.json", "2");
    assert_eq!(text1, text4, "text must be deterministic across -j1 and -j4");
    assert_eq!(json1, json4, "JSON must be deterministic across -j1 and -j4");
    assert!(
        text1.contains("note: verify.ownership.cmdline_skipped_groups 4 across 2 site(s)"),
        "{text1}"
    );
    assert!(
        text1.contains("dep/a.h:1:1 (DEP_NO_A) in 2 observer(s) (first ")
            && text1.contains("dep/b.h:1:1 (DEP_WANT_B) in 2 observer(s) (first "),
        "{text1}"
    );
    let cs = json1
        .get("agreement")
        .and_then(|a| a.get("cmdline_skipped"))
        .expect("agreement.cmdline_skipped");
    assert_eq!(cs.get("groups").and_then(Value::as_u64), Some(4));
    assert_eq!(cs.get("sites").and_then(Value::as_u64), Some(2));
    assert_eq!(
        json1
            .get("ownership")
            .and_then(|o| o.get("counters"))
            .and_then(|c| c.get("verify.ownership.cmdline_skipped_groups"))
            .and_then(Value::as_u64),
        Some(4)
    );
}

// ----- WP-220 fix round 2, step 8: a declared line verify does not observe ----------

/// One probe of [`wp220_v_declared_lines_are_observed`]: the fixture `name`
/// with pre-image `pre`, post-image `post` and the declared text `text`
/// (rule first). `Err` is `slip declare`'s first error line; `Ok` the
/// verify run's output and report.
fn v_probe(
    name: &str,
    pre: &[(&str, &str)],
    post: &[(&str, &str)],
    text: &str,
) -> (Fixture, Result<(Out, Value), String>) {
    let f = Fixture::new(name);
    for (rel, t) in pre {
        f.both(rel, t);
    }
    let mains: Vec<&str> = pre.iter().map(|(r, _)| *r).collect();
    f.db(&mains);
    let plan = f.parse();
    for (rel, t) in post {
        f.write(&format!("post/{rel}"), t);
    }
    f.write("t.txt", text);
    let mut s = Vec::new();
    let mut extra = image(&f, &mut s);
    extra.extend(["--owned", "s"]);
    let out = declare(&f, &plan, "t.txt", &extra);
    if out.code() != Some(0) {
        let error =
            out.stderr.lines().find(|l| l.starts_with("slip: t.txt:")).unwrap_or("").to_owned();
        return (f, Err(error));
    }
    let answer = verify_declared(&f, &plan);
    (f, Ok(answer))
}

/// `(name, held, via, unfit)` of each `agreement.kept` entry; the name is
/// that of an entity that has the key through a rule (§9.4), else `-`.
fn v_kept(report: &Value) -> Vec<(String, u64, u64, u64)> {
    get(report, "agreement.kept")
        .as_array()
        .unwrap()
        .iter()
        .map(|k| {
            let name = k.get("name").and_then(Value::as_str).unwrap_or("-").to_owned();
            (name, u64_at(k, "held"), u64_at(k, "via"), u64_at(k, "unfit"))
        })
        .collect()
}

// WP-220 fix round 2, step 8 (design 220r §7): the implementer's variant
// probes of the bug class "a declared line verify does not observe", each
// through `slip declare` and `slip verify` on a real tree. Every list
// (`kept`, `placed`, `created`, `removed`, `changed`, `existing`) with a
// key no unit has, an entity of a kind `kept` cannot name, a key a rule
// produces and a key in a second list; `placed` of a unit the pre-image
// has; `kept` with no rule; `kept` of a TU-local unit two observers see.
// A line either binds and is proved (`agreement.kept`), is a permission
// that weakens nothing (`created`, `removed`, `changed`), or is refused.
#[test]
#[allow(clippy::too_many_lines, reason = "one table of probes")]
fn wp220_v_declared_lines_are_observed() {
    const PRE: &str = "namespace legacy { int s() { return 1; } int m() { return 2; } \
                       struct C { int f() { return 3; } }; }\n\
                       int u() { return legacy::s() + legacy::m() + legacy::C{}.f(); }\n";
    // `s` stays, `m` and `C` move: the right image.
    const RIGHT: &str = "namespace legacy { int s() { return 1; } }\n\
                         namespace acme { int m() { return 2; } struct C { int f() { return 3; } }; }\n\
                         int u() { return legacy::s() + acme::m() + acme::C{}.f(); }\n";
    // `s` moved too: wrong when `s` is kept.
    const MOVED: &str = "namespace acme { int s() { return 1; } }\n\
                         namespace acme { int m() { return 2; } struct C { int f() { return 3; } }; }\n\
                         int u() { return acme::s() + acme::m() + acme::C{}.f(); }\n";
    const R: &str = "relocate legacy => :: acme\n";
    // Two observers, each with its own TU-local `legacy::s()` (one key).
    const LA: &str = "namespace legacy { static int s() { return 1; } int m() { return 2; } }\n\
                      int ua() { return legacy::s() + legacy::m(); }\n";
    const LB: &str = "namespace legacy { static int s() { return 3; } int m(); }\n\
                      int ub() { return legacy::s() + legacy::m(); }\n";
    const PA: &str = "namespace legacy { static int s() { return 1; } }\n\
                      namespace acme { int m() { return 2; } }\n\
                      int ua() { return legacy::s() + acme::m(); }\n";
    const PB: &str = "namespace legacy { static int s() { return 3; } }\nnamespace acme { int m(); }\n\
                      int ub() { return legacy::s() + acme::m(); }\n";
    let pre = [("a.cpp", PRE)];
    let refused = |name: &str, text: &str, line: u32, kind: &str| {
        let (_fixture, result) = v_probe(name, &pre, &[("a.cpp", RIGHT)], text);
        let e = result.map(|(o, _)| o).unwrap_err();
        assert!(e.starts_with(&format!("slip: t.txt:{line}: {kind}: ")), "{name}: {e}");
    };
    // A key no unit has, in every list: `no unit` in the images the list
    // resolves in.
    for list in ["kept", "placed", "created", "removed", "changed", "existing"] {
        refused(
            &format!("v-nokey-{list}"),
            &format!("{R}{list} @0123456789abcdef\n"),
            2,
            "no unit",
        );
    }
    // A kind `kept` cannot name: refused for `kept`, `placed` and
    // `existing`; a permission (`created`, `removed`, `changed`) may name
    // any unit and weakens nothing: with `kept legacy::s()`, verified.
    refused("v-unfit-kept", &format!("{R}kept legacy::C::f()\n"), 2, "refused");
    refused("v-unfit-placed", &format!("{R}placed acme::C::f()\n"), 2, "refused");
    refused("v-unfit-existing", &format!("{R}existing legacy::C::f()\n"), 2, "refused");
    refused("v-ns-kept", &format!("{R}kept legacy\n"), 2, "refused");
    refused("v-ns-placed", &format!("{R}placed acme\n"), 2, "refused");
    for (list, name) in
        [("created", "acme::C::f()"), ("removed", "legacy::C::f()"), ("changed", "legacy::C::f()")]
    {
        let (_fixture, result) = v_probe(
            &format!("v-unfit-{list}"),
            &pre,
            &[("a.cpp", RIGHT)],
            &format!("{R}kept legacy::s()\n{list} {name}\n"),
        );
        let (out, report) = result.unwrap();
        assert_verdict(&out, &report, "verified");
        assert_eq!(v_kept(&report), [("-".to_owned(), 1, 0, 0)], "{list}: {out:?}");
    }
    // A key a rule produces: an entity rule on the kept entity (E2), either
    // order.
    refused(
        "v-produced-kept",
        "relocate [function] legacy::m() => :: acme\nkept legacy::m()\n",
        2,
        "refused",
    );
    refused(
        "v-produced-kept-first",
        "kept legacy::m()\nrelocate [function] legacy::m() => :: acme\n",
        1,
        "refused",
    );
    // The key a namespace rule produces (`acme`, absent from the pre-image):
    // no unit for the lists that resolve in the pre-images; `created acme`
    // binds the post-image's `acme` under the rule, which is `legacy`'s key:
    // a permission no observer uses, a report line that weakens nothing
    // (design 220r §1.3).
    for list in ["kept", "removed", "changed", "existing"] {
        refused(&format!("v-produced-{list}"), &format!("{R}{list} acme\n"), 2, "no unit");
    }
    let (_fixture, result) = v_probe(
        "v-produced-created",
        &pre,
        &[("a.cpp", RIGHT)],
        &format!("{R}created acme\nkept legacy::s()\n"),
    );
    let (out, report) = result.unwrap();
    assert_verdict(&out, &report, "verified");
    assert!(
        out.stdout
            .lines()
            .any(|l| l.starts_with("exemption created ") && l.ends_with(" observers 0")),
        "{out:?}"
    );
    // A key in a second list: `kept` or `placed` with `removed` is refused,
    // `kept` with `placed` is a duplicate; `kept` with `changed` or
    // `created` is legal and proved.
    refused(
        "v-two-kept-removed",
        &format!("{R}kept legacy::s()\nremoved legacy::s()\n"),
        2,
        "refused",
    );
    refused(
        "v-two-removed-placed",
        &format!("{R}removed legacy::s()\nplaced legacy::s()\n"),
        3,
        "refused",
    );
    refused(
        "v-two-kept-placed",
        &format!("{R}kept legacy::s()\nplaced legacy::s()\n"),
        3,
        "duplicate",
    );
    for list in ["changed", "created"] {
        let (_fixture, result) = v_probe(
            &format!("v-two-kept-{list}"),
            &pre,
            &[("a.cpp", RIGHT)],
            &format!("{R}kept legacy::s()\n{list} legacy::s()\n"),
        );
        let (out, report) = result.unwrap();
        assert_verdict(&out, &report, "verified");
        assert_eq!(v_kept(&report), [("-".to_owned(), 1, 0, 0)], "{list}: {out:?}");
    }
    // `kept` and `placed` with no rule: nothing could move the entity.
    refused("v-norule-kept", "kept legacy::s()\n", 1, "refused");
    refused("v-norule-placed", "placed legacy::s()\n", 1, "refused");
    // `placed` of a unit the pre-image has: it is a kept key, proved held
    // when it stays; when it moved, `placed` by its new name is `via` and
    // the run is not verified, and by its old name binds nothing.
    let (_fixture, result) =
        v_probe("v-placed-stayer", &pre, &[("a.cpp", RIGHT)], &format!("{R}placed legacy::s()\n"));
    let (out, report) = result.unwrap();
    assert_verdict(&out, &report, "verified");
    assert_eq!(v_kept(&report), [("-".to_owned(), 1, 0, 0)], "{out:?}");
    for (name, text) in
        [("v-moved-kept", "kept legacy::s()"), ("v-moved-placed", "placed acme::s()")]
    {
        let (_fixture, result) = v_probe(name, &pre, &[("a.cpp", MOVED)], &format!("{R}{text}\n"));
        let (out, report) = result.unwrap();
        assert_verdict(&out, &report, "not_verified");
        assert_eq!(v_kept(&report), [("acme::s()".to_owned(), 0, 1, 0)], "{name}: {out:?}");
        assert!(
            out.stdout.contains(" acme::s()\n") && out.stdout.contains("\n  moved "),
            "{out:?}"
        );
    }
    let (_fixture, result) = v_probe(
        "v-moved-placed-old",
        &pre,
        &[("a.cpp", MOVED)],
        &format!("{R}placed legacy::s()\n"),
    );
    let e = result.map(|(o, _)| o).unwrap_err();
    assert!(e.starts_with("slip: t.txt:2: no unit: "), "{e}");
    // `kept` of a TU-local unit two observers see (one key, two entities):
    // held by both when both stay; with no line, stale in both.
    let local = [("a.cpp", LA), ("b.cpp", LB)];
    let post = [("a.cpp", PA), ("b.cpp", PB)];
    let (_fixture, result) =
        v_probe("v-local-kept", &local, &post, &format!("{R}kept legacy::s()\n"));
    let (out, report) = result.unwrap();
    assert_verdict(&out, &report, "verified");
    assert_eq!(v_kept(&report), [("-".to_owned(), 2, 0, 0)], "{out:?}");
    let (_fixture, result) = v_probe("v-local-none", &local, &post, R);
    let (out, report) = result.unwrap();
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(get(&report, "agreement.stale").as_array().unwrap().len(), 2, "{out:?}");
}

/// WP-218 fix round 2, MF-1: ledger row 80's guard (`kiln/var-template-ctad-
/// undeduced`) no longer refuses a C++23 translation unit that includes
/// libc++'s `<ranges>`. libc++ 19's `ranges::to` (`__ranges/to.h`,
/// `_Deducer`) does class template argument deduction through a template
/// template parameter, which Kiln types with an undeduced placeholder in
/// the pattern; before the round every unit of such a translation unit was
/// refused (review b: 22779 of 22779). The guard now reads name
/// expressions only. Every finding is listed (`--findings`). Requires
/// libc++ 19 headers (checked by `cargo xtask ci` preflight); panics if absent.
///
/// Control (runs on every host; it needs no libc++): the row-80 shape (a
/// reference to a variable template specialization declared with a CTAD
/// placeholder) pins today's behaviour at the Kiln pin `7445c40de`. Kiln
/// WP-3912 types the reference with the specialization's deduced type, so
/// ledger row 80's removal trigger is met, its guard is unreachable, and
/// the translation unit is NOT refused: verify gives `verified` on the
/// unchanged image. The guard itself is deleted in follow-up WP-236.
#[test]
fn wp218_fr2_ranges_cxx23_libcxx_not_refused_by_var_ctad_gate() {
    const CAUSE: &str = "kiln/var-template-ctad-undeduced";
    let run = |name: &str, src: &str, flags: &str| {
        let f = Fixture::new(name);
        f.both("t.cpp", src);
        let dir = Fixture::text(&f.path("s"));
        f.write(
            "cdb.json",
            &format!(
                "[{{\"directory\": \"{dir}\", \"file\": \"t.cpp\", \"command\": \"clang++ \
                 {flags} -c t.cpp\"}}]\n"
            ),
        );
        let plan = f.parse();
        let mut s = Vec::new();
        let mut args = image(&f, &mut s);
        args.extend(["--findings", "1000000"]);
        let (out, report) = f.verify_report(&plan, &args);
        let states = states(&report);
        assert_eq!(states[3..], [0, 0, 0, 0], "parsed: {out:?}");
        assert_eq!(u64_at(&report, "findings.listed"), u64_at(&report, "findings.total"));
        let text = std::fs::read_to_string(f.path("report.json")).unwrap();
        let refused = text.contains(CAUSE) || out.stdout.contains(CAUSE);
        let [(o, _)] = f.observers(&plan).try_into().expect("one observer");
        let hidden = ["map", "verify"].map(|phase| hidden_causes(&f.shard(&plan, phase, 0, &o).0));
        (out, report, refused, hidden)
    };
    // Control: Kiln WP-3912 (pin `7445c40de`) deduces `vt2<int>`'s type, so
    // row 80's guard no longer trips (ledger row 80 met; WP-236 deletes it).
    let (out, report, refused, hidden) = run(
        "wp218-var-ctad-gate",
        "template <class T> struct H2 { H2(T) {} };\n\
         template <class T> inline H2 vt2 = T{};\nauto *use = &vt2<int>;\n",
        "-std=c++20",
    );
    assert!(!refused, "the row-80 shape is refused at Kiln WP-3912: {}", out.stdout);
    assert_verdict(&out, &report, "verified");
    assert_eq!(hidden, [BTreeMap::new(), BTreeMap::new()]);
    assert!(
        Path::new("/usr/lib/llvm-19/include/c++/v1/ranges").exists(),
        "libc++ 19 headers missing (/usr/lib/llvm-19/include/c++/v1/ranges); install libc++-19-dev libc++abi-19-dev"
    );
    let (out, _, refused, hidden) = run(
        "wp218-ranges",
        "#include <ranges>\nint main() { return 0; }\n",
        "-std=c++23 -stdlib=libc++",
    );
    assert!(!refused, "<ranges> refused by row 80: {}", out.stdout);
    // WP-341 masking audit: in libc++, the satisfactions of
    // `__weakly_equality_comparable_with<unsigned long, [const] std::byte *>`
    // keep `substitution/unaccounted` behind `substitution/row-unresolved`.
    // No finding names them, so the shards' counters pin them. Kiln WP-4824
    // (WP-352) keeps the non-type argument of `ranges::borrowed_subrange_t`
    // as written, so the `spelling/arg` it kept behind `spelling/decltype`
    // is gone: its hidden count is 0 (was 1), and no counter lists it.
    let want: BTreeMap<String, u64> =
        [("unaccounted.substitution.unaccounted".to_owned(), 2)].into();
    assert_eq!(hidden, [want.clone(), want], "{}", out.stdout);
}

/// The causes with a text that a shard's keys have behind their first
/// cause (WP-341): for each, its `digest.causes.*` count less its
/// `digest.cause.*` count, where that is not zero.
fn hidden_causes(shard: &Shard) -> BTreeMap<String, u64> {
    shard
        .counters
        .iter()
        .filter_map(|c| {
            let cause = c.name.strip_prefix("digest.causes.")?;
            let first = counter(shard, &format!("digest.cause.{cause}")).unwrap_or(0);
            let hidden = c.value.checked_sub(first).filter(|&n| n > 0);
            let text = cause.starts_with("unsupported.") || cause.starts_with("unaccounted.");
            text.then_some((cause.to_owned(), hidden?))
        })
        .collect()
}

/// WP-220 re-check d (N1): WP-4696 and WP-4712 complete the 29
/// libstdc++ `DefaultArg` accounts. This move now verifies.
#[test]
fn wp231_type_traits_repro_verifies_complete_default_arguments() {
    let f = Fixture::new("wp231-type-traits");
    f.write(
        "s/a.cpp",
        "#include <cstdint>\n\
         #include <type_traits>\n\
         namespace legacy { int m() { return 2; } }\n\
         int u() { return legacy::m(); }\n",
    );
    f.write(
        "post/a.cpp",
        "#include <cstdint>\n\
         #include <type_traits>\n\
         namespace acme { int m() { return 2; } }\n\
         int u() { return acme::m(); }\n",
    );
    let dir = Fixture::text(&f.path("s"));
    f.write(
        "cdb.json",
        &format!(
            "[{{\"directory\": \"{dir}\", \"file\": \"a.cpp\", \"command\": \"clang++ \
             -std=c++20 -c a.cpp\"}}]\n"
        ),
    );
    let plan = f.parse();
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut extra = img.clone();
    extra.extend(["--owned", "s"]);
    f.write("t.txt", "relocate legacy => :: acme\n");
    let dec = declare(&f, &plan, "t.txt", &extra);
    assert_eq!(dec.code(), Some(0), "{dec:?}");

    let mut args = img.clone();
    args.extend(["--declared", "d.decl", "--locate", "64"]);
    let (out, rep) = f.verify_report(&plan, &args);
    assert_verdict(&out, &rep, "verified");
    assert_eq!(states(&rep), [1, 0, 0, 0, 0, 0, 0], "{out:?}");
    assert_eq!(u64_at(&rep, "findings.total"), 0, "{out:?}");
    assert!(groups(&rep).is_empty(), "{out:?}");
}

/// WP-231: an unused alias template with a dependent default argument verifies
/// in both an owned header and a read-only header.
#[test]
fn wp231_unused_alias_template_headers() {
    let hdr = "\
#pragma once
template <unsigned long N> struct W {};
template <class T, unsigned long N = alignof(typename T::X)> using Al = W<N>;
";
    for (tag, ro) in [("owned", false), ("readonly", true)] {
        let f = Fixture::new(&format!("wp231-unused-alias-{tag}"));
        if ro {
            f.both("dep/al.h", hdr);
        } else {
            f.both("al.h", hdr);
        }
        let inc = if ro { "dep/al.h" } else { "al.h" };
        f.write(
            "s/a.cpp",
            &format!(
                "#include \"{inc}\"\n\
                 namespace legacy {{ int m() {{ return 2; }} }}\n\
                 int u() {{ return legacy::m(); }}\n"
            ),
        );
        f.write(
            "post/a.cpp",
            &format!(
                "#include \"{inc}\"\n\
                 namespace acme {{ int m() {{ return 2; }} }}\n\
                 int u() {{ return acme::m(); }}\n"
            ),
        );
        let dir = Fixture::text(&f.path("s"));
        f.write(
            "cdb.json",
            &format!(
                "[{{\"directory\": \"{dir}\", \"file\": \"a.cpp\", \"command\": \"clang++ \
                 -std=c++20 -c a.cpp\"}}]\n"
            ),
        );
        let plan = f.parse();
        let mut s = Vec::new();
        let img = image(&f, &mut s);
        let mut extra = img.clone();
        extra.extend(["--owned", "s"]);
        if ro {
            extra.extend(["--readonly", "s/dep"]);
        }
        f.write("t.txt", "relocate legacy => :: acme\n");
        let dec = declare(&f, &plan, "t.txt", &extra);
        assert_eq!(dec.code(), Some(0), "{tag}: {dec:?}");

        let mut args = img.clone();
        args.extend(["--declared", "d.decl"]);
        let (out, rep) = f.verify_report(&plan, &args);
        assert_eq!(out.code(), Some(0), "{tag}: {out:?}");
        assert_eq!(rep.get("verdict").and_then(Value::as_str), Some("verified"), "{tag}: {rep:?}");
    }
}

/// WP-231: an alias template with a dependent default used with an owned
/// type. WP-313 reads the default key (Kiln WP-4481), which detects the
/// changed binding alongside `Al::<operands>`.
#[test]
fn wp231_used_alias_template_good_and_wrong() {
    let used_hdr = "\
#pragma once
struct Base { struct X { int m; }; };
template <unsigned long N> struct W {};
template <class T, unsigned long N = alignof(typename T::X)> using Al = W<N>;
";
    let run_case = |tag: &str, pre_cpp: &str, post_cpp: &str, rule: &str, binds_base: bool| {
        let f = Fixture::new(tag);
        // Distinguish the two bindings in Clang, keeping their alignments
        // equal in the images sent to Slip so the result type stays equal.
        f.write(
            "clang/al.h",
            &used_hdr.replace("struct Base { struct X", "struct Base { struct alignas(64) X"),
        );
        for (side, source, uses_base) in [("pre", pre_cpp, false), ("post", post_cpp, binds_base)] {
            let path = format!("clang/{side}.cpp");
            f.write(
                &path,
                &format!("{source}static_assert(__is_same(decltype(a), W<64>) == {uses_base});\n"),
            );
            let mut clang = oracle::oracle().compile();
            clang
                .env("TMPDIR", f.path("clang"))
                .args(["-std=c++20", "-fsyntax-only"])
                .arg(f.path(&path));
            let out = run_bounded(clang);
            assert_eq!(out.code(), Some(0), "{tag}, {side}: {out:?}");
        }
        f.both("al.h", used_hdr);
        f.write("s/a.cpp", pre_cpp);
        f.write("post/a.cpp", post_cpp);
        let dir = Fixture::text(&f.path("s"));
        f.write(
            "cdb.json",
            &format!(
                "[{{\"directory\": \"{dir}\", \"file\": \"a.cpp\", \"command\": \"clang++ \
                 -std=c++20 -c a.cpp\"}}]\n"
            ),
        );
        let plan = f.parse();
        let mut s = Vec::new();
        let img = image(&f, &mut s);
        let mut extra = img.clone();
        extra.extend(["--owned", "s"]);
        f.write("t.txt", rule);
        let dec = declare(&f, &plan, "t.txt", &extra);
        assert_eq!(dec.code(), Some(0), "{tag}: {dec:?}");
        let mut args = img.clone();
        args.extend(["--declared", "d.decl"]);
        f.verify_report(&plan, &args)
    };
    // Good image
    let (out, rep) = run_case(
        "wp231-used-alias-good",
        "#include \"al.h\"\n\
         namespace legacy { struct S : Base { struct X { int m; }; }; }\n\
         Al<legacy::S> a;\n",
        "#include \"al.h\"\n\
         namespace acme { struct S : Base { struct X { int m; }; }; }\n\
         Al<acme::S> a;\n",
        "relocate legacy => :: acme\n",
        false,
    );
    assert_verdict(&out, &rep, "verified");
    assert_eq!(states(&rep), [1, 0, 0, 0, 0, 0, 0], "{out:?}");
    assert_eq!(u64_at(&rep, "findings.total"), 0, "{out:?}");
    assert!(groups(&rep).is_empty(), "{out:?}");

    // Wrong image: `legacy::S::X` renamed to `h`, so `Al<legacy::S>` silently binds `Base::X`.
    let (out, rep) = run_case(
        "wp231-used-alias-wrong",
        "#include \"al.h\"\n\
         namespace legacy { struct S : Base { struct X { int m; }; }; }\n\
         Al<legacy::S> a;\n",
        "#include \"al.h\"\n\
         namespace legacy { struct S : Base { struct h { int m; }; }; }\n\
         Al<legacy::S> a;\n",
        "relocate legacy::S::X => legacy::S :: h\n",
        true,
    );
    assert_verdict(&out, &rep, "not_verified");
    assert_eq!(states(&rep), [0, 0, 1, 0, 0, 0, 0], "{out:?}");
    assert_eq!(u64_at(&rep, "observers.indeterminate_only"), 0, "{out:?}");
    let expected = [
        ("derived_changed", "Al::<operands>"),
        ("derived_changed", "bindings in default argument 2 of Al for <legacy::S>"),
    ];
    assert_eq!(u64_at(&rep, "findings.total"), 2, "{out:?}");
    assert_eq!(
        groups(&rep),
        expected.map(|(kind, name)| (kind.to_owned(), name.to_owned())),
        "{out:?}"
    );
}

// ----- WP-251: unsplit namespace view / AArch64 hidden `std` --------------------

/// Runs `slip parse`, `slip declare --owned s [--readonly dep]`, and
/// `slip verify` over a pre/post pair of `m.cpp` (with an optional read-only
/// `dep/d.h` and optional extra compiler flags) under `rule`.
fn wp251_run_flags(
    name: &str,
    pre: &str,
    post: &str,
    rule: &str,
    dep: Option<&str>,
    extra_flags: &str,
) -> (Out, Value) {
    let f = Fixture::new(name);
    f.write("s/m.cpp", pre);
    f.write("post/m.cpp", post);
    let dir = Fixture::text(&f.path("s"));
    let mut ro_flag: Option<String> = None;
    let inc_flag = if let Some(dep_src) = dep {
        f.write("dep/d.h", dep_src);
        let dep_dir = Fixture::text(&f.path("dep"));
        ro_flag = Some(dep_dir.clone());
        format!("-I{dep_dir} ")
    } else {
        String::new()
    };
    let flags = if extra_flags.is_empty() { String::new() } else { format!("{extra_flags} ") };
    f.write(
        "cdb.json",
        &format!(
            "[{{\"directory\": \"{dir}\", \"file\": \"m.cpp\", \"command\": \"clang++ \
             -std=c++20 {flags}{inc_flag}-c m.cpp\"}}]\n"
        ),
    );
    let plan = f.parse();
    f.write("reloc.txt", &format!("{rule}\n"));
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut dargs = vec![
        "declare",
        "--plan",
        &plan,
        "--store",
        "store",
        "--from",
        "reloc.txt",
        "--out",
        "d.decl",
        "--owned",
        "s",
    ];
    if let Some(ref ro) = ro_flag {
        dargs.extend(["--readonly", ro.as_str()]);
    }
    dargs.extend(img.iter().copied());
    let decl_out = f.slip(&dargs);
    assert_eq!(decl_out.code(), Some(0), "declare failed for {name}: {decl_out:?}");

    let mut vargs = img;
    vargs.extend(["--declared", "d.decl"]);
    f.verify_report(&plan, &vargs)
}

fn wp251_run(name: &str, pre: &str, post: &str, rule: &str, dep: Option<&str>) -> (Out, Value) {
    wp251_run_flags(name, pre, post, rule, dep, "")
}

/// WP-251 base repro (review-234 F9 / probe `p12`): `#include <cstdlib>`,
/// TU-scope `using namespace std;`, and `abs(-1)` in `legacy::g` under
/// `relocate legacy => ::acme` must verify (kills M1).
#[test]
fn wp251_tu_scope_using_namespace_std_verifies() {
    let pre = "#include <cstdlib>\nusing namespace std;\nnamespace legacy { int g() { return abs(-1); } }\n";
    let post = "#include <cstdlib>\nusing namespace std;\nnamespace acme { int g() { return abs(-1); } }\n";
    let (out, report) = wp251_run("wp251-base", pre, post, "relocate legacy => :: acme", None);
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0]);
    assert!(groups(&report).is_empty(), "{out:?}");
}

/// WP-251 variant: nested `std` namespaces (`std::chrono`, `std::ranges`, inline `std::__1`).
#[test]
fn wp251_nested_std_namespaces_verify() {
    let dep = "namespace std {\n  inline namespace __1 {\n    int v();\n    namespace chrono { int secs(); }\n    namespace ranges { int r(); }\n  }\n}\n";
    let pre = "#include \"d.h\"\nusing namespace std::chrono;\nusing namespace std::ranges;\nusing namespace std::__1;\nnamespace legacy { int g() { return secs() + r() + v(); } }\n";
    let post = "#include \"d.h\"\nusing namespace std::chrono;\nusing namespace std::ranges;\nusing namespace std::__1;\nnamespace acme { int g() { return secs() + r() + v(); } }\n";
    let (out, report) =
        wp251_run("wp251-nested-std", pre, post, "relocate legacy => :: acme", Some(dep));
    assert_verdict(&out, &report, "verified");
    assert!(groups(&report).is_empty(), "{out:?}");
}

/// WP-251 variant: `using namespace std;` inside the moved namespace.
#[test]
fn wp251_using_namespace_std_inside_moved_namespace_verifies() {
    let pre = "#include <cstdlib>\nnamespace legacy { using namespace std; int g() { return abs(-1); } }\n";
    let post =
        "#include <cstdlib>\nnamespace acme { using namespace std; int g() { return abs(-1); } }\n";
    let (out, report) = wp251_run("wp251-in-legacy", pre, post, "relocate legacy => :: acme", None);
    assert_verdict(&out, &report, "verified");
    assert!(groups(&report).is_empty(), "{out:?}");
}

/// WP-251 variant: using-directive naming a non-`std` dependency namespace
/// containing an inline namespace and `extern "C"` declaration.
#[test]
fn wp251_using_namespace_non_std_dependency_verifies() {
    let dep = "namespace ext { inline namespace v1 { extern \"C\" int c_fn(); int h(); } }\n";
    let pre = "#include \"d.h\"\nusing namespace ext;\nnamespace legacy { int g() { return h() + c_fn(); } }\n";
    let post = "#include \"d.h\"\nusing namespace ext;\nnamespace acme { int g() { return h() + c_fn(); } }\n";
    let (out, report) =
        wp251_run("wp251-dep-ext", pre, post, "relocate legacy => :: acme", Some(dep));
    assert_verdict(&out, &report, "verified");
    assert!(groups(&report).is_empty(), "{out:?}");
}

/// WP-251 variant: `using namespace ::std;`.
#[test]
fn wp251_using_namespace_global_std_verifies() {
    let pre = "#include <cstdlib>\nusing namespace ::std;\nnamespace legacy { int g() { return abs(-1); } }\n";
    let post = "#include <cstdlib>\nusing namespace ::std;\nnamespace acme { int g() { return abs(-1); } }\n";
    let (out, report) =
        wp251_run("wp251-global-std", pre, post, "relocate legacy => :: acme", None);
    assert_verdict(&out, &report, "verified");
    assert!(groups(&report).is_empty(), "{out:?}");
}

/// WP-251 variant: namespace aliases to `std` and `::std` at TU scope and inside `legacy`.
#[test]
fn wp251_namespace_alias_to_std_verifies() {
    let pre = "#include <cstdlib>\nnamespace s1 = std;\nnamespace s2 = ::std;\nnamespace legacy { namespace s3 = ::std; int g() { return s1::abs(-1) + s2::abs(-2) + s3::abs(-3); } }\n";
    let post = "#include <cstdlib>\nnamespace s1 = std;\nnamespace s2 = ::std;\nnamespace acme { namespace s3 = ::std; int g() { return s1::abs(-1) + s2::abs(-2) + s3::abs(-3); } }\n";
    let (out, report) = wp251_run("wp251-alias-std", pre, post, "relocate legacy => :: acme", None);
    assert_verdict(&out, &report, "verified");
    assert!(groups(&report).is_empty(), "{out:?}");
}

/// WP-251 variant: using-declaration `using std::abs;` at TU scope and inside `legacy`.
#[test]
fn wp251_using_declaration_std_abs_verifies() {
    let pre = "#include <cstdlib>\nusing std::abs;\nnamespace legacy { using std::labs; long g() { return abs(-1) + labs(-2L); } }\n";
    let post = "#include <cstdlib>\nusing std::abs;\nnamespace acme { using std::labs; long g() { return abs(-1) + labs(-2L); } }\n";
    let (out, report) = wp251_run("wp251-udecl-std", pre, post, "relocate legacy => :: acme", None);
    assert_verdict(&out, &report, "verified");
    assert!(groups(&report).is_empty(), "{out:?}");
}

/// WP-251 variant: all shapes under a nested relocation rule (`relocate legacy => legacy :: sub`
/// produces 0 findings and `observer verified == 1`; `relocate legacy::sub => :: acme` produces
/// full `verdict verified`).
#[test]
fn wp251_nested_relocation_rule_variants() {
    let dep = "namespace ext { inline namespace v1 { extern \"C\" int c_fn(); int h(); } }\n\
               namespace std { namespace chrono { int secs(); } }\n";
    let pre = "#include <cstdlib>\n#include \"d.h\"\n\
               using namespace std;\nusing namespace ::std;\nusing namespace std::chrono;\nusing namespace ext;\n\
               namespace s1 = std;\nusing std::abs;\n\
               namespace legacy {\n\
                 using namespace std;\n\
                 namespace s2 = ::std;\n\
                 using std::labs;\n\
                 long g() { return abs(-1) + s1::abs(-2) + s2::abs(-3) + labs(-4L) + h() + c_fn() + secs(); }\n\
               }\n";
    let post = "#include <cstdlib>\n#include \"d.h\"\n\
                using namespace std;\nusing namespace ::std;\nusing namespace std::chrono;\nusing namespace ext;\n\
                namespace s1 = std;\nusing std::abs;\n\
                namespace legacy { namespace sub {\n\
                  using namespace std;\n\
                  namespace s2 = ::std;\n\
                  using std::labs;\n\
                  long g() { return abs(-1) + s1::abs(-2) + s2::abs(-3) + labs(-4L) + h() + c_fn() + secs(); }\n\
                } }\n";
    let (out, report) = wp251_run(
        "wp251-nested-into-sub",
        pre,
        post,
        "relocate legacy => legacy :: sub",
        Some(dep),
    );
    // Digest comparison has 0 findings (`observer verified == 1`): none of `std`, `std::chrono`,
    // `ext`, or the aliases/using-declarations receive a spurious part. (Agreement's `stale`
    // separately flags outer `legacy` enclosing `legacy::sub`.)
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0], "{out:?}");
    assert!(groups(&report).is_empty(), "{out:?}");

    // Moving a nested namespace out (`relocate legacy::sub => :: acme`) verifies end-to-end.
    let pre2 = "#include <cstdlib>\n#include \"d.h\"\n\
                using namespace std;\nusing namespace ext;\nnamespace s1 = std;\n\
                namespace legacy { int keep(); namespace sub { using namespace std; int g() { return abs(-1) + s1::abs(-2) + h(); } } }\n";
    let post2 = "#include <cstdlib>\n#include \"d.h\"\n\
                 using namespace std;\nusing namespace ext;\nnamespace s1 = std;\n\
                 namespace legacy { int keep(); }\n\
                 namespace acme { using namespace std; int g() { return abs(-1) + s1::abs(-2) + h(); } }\n";
    let (out2, report2) = wp251_run(
        "wp251-nested-out-of-sub",
        pre2,
        post2,
        "relocate legacy::sub => :: acme",
        Some(dep),
    );
    assert_verdict(&out2, &report2, "verified");
    assert!(groups(&report2).is_empty(), "{out2:?}");
}

/// WP-251 adversarial variants: `va_list` (`<cstdarg>`, referencing `AArch64`'s `std::__va_list`)
/// alongside `using namespace std;`, and `new int` (creating `implicit_std`) before an owned
/// `namespace std`.
#[test]
fn wp251_va_list_and_new_before_owned_std_verify() {
    let pre_va = "#include <cstdlib>\n#include <cstdarg>\nusing namespace std;\nnamespace legacy { int g(va_list ap) { (void)ap; return abs(-1); } }\n";
    let post_va = "#include <cstdlib>\n#include <cstdarg>\nusing namespace std;\nnamespace acme { int g(va_list ap) { (void)ap; return abs(-1); } }\n";
    let (out_va, report_va) =
        wp251_run("wp251-va-list", pre_va, post_va, "relocate legacy => :: acme", None);
    assert_verdict(&out_va, &report_va, "verified");
    assert!(groups(&report_va).is_empty(), "{out_va:?}");

    let pre_new = "int *p = new int;\nnamespace std { int f(); }\nusing namespace std;\nnamespace legacy { int g() { return f(); } }\n";
    let post_new = "int *p = new int;\nnamespace std { int f(); }\nusing namespace std;\nnamespace acme { int g() { return f(); } }\n";
    let (out_new, report_new) =
        wp251_run("wp251-new-std", pre_new, post_new, "relocate legacy => :: acme", None);
    assert_verdict(&out_new, &report_new, "verified");
    assert!(groups(&report_new).is_empty(), "{out_new:?}");
}

/// WP-251 soundness regression: a real split namespace (`legacy` opened in a read-only header
/// and moved to `acme` or `legacy::sub`) MUST still be rejected with `(the part the rule leaves)`
/// even when `using namespace std;` is in the same file, while `std` itself has no finding.
#[test]
fn wp251_real_split_namespace_still_rejects() {
    let dep = "namespace legacy { int old(); }\n";
    let pre = "#include \"d.h\"\n#include <cstdlib>\nusing namespace std;\nusing namespace legacy;\nnamespace legacy { int g() { return abs(-1); } }\n";
    let post_acme = "#include \"d.h\"\n#include <cstdlib>\nusing namespace std;\nusing namespace legacy;\nnamespace acme { int g() { return abs(-1); } }\n";
    let (out1, report1) =
        wp251_run("wp251-split-acme", pre, post_acme, "relocate legacy => :: acme", Some(dep));
    assert_verdict(&out1, &report1, "not_verified");
    let g1 = groups(&report1);
    assert!(
        g1.iter().any(
            |(k, n)| k == "added" && n == "<using_directive legacy (the part the rule leaves)>"
        ),
        "real split must keep part label: {g1:?}"
    );
    assert!(g1.iter().all(|(_, n)| !n.contains("std")), "unsplit std must have no finding: {g1:?}");

    let post_sub = "#include \"d.h\"\n#include <cstdlib>\nusing namespace std;\nusing namespace legacy;\nnamespace legacy { namespace sub { int g() { return abs(-1); } } }\n";
    let (out2, report2) =
        wp251_run("wp251-split-sub", pre, post_sub, "relocate legacy => legacy :: sub", Some(dep));
    assert_verdict(&out2, &report2, "not_verified");
    let g2 = groups(&report2);
    assert!(
        g2.iter().any(
            |(k, n)| k == "added" && n == "<using_directive legacy (the part the rule leaves)>"
        ),
        "nested real split must keep part label: {g2:?}"
    );
    assert!(g2.iter().all(|(_, n)| !n.contains("std")), "unsplit std must have no finding: {g2:?}");
}

/// WP-251 FR1 F1 (review-251 `p10w`/`p10`/`p10v`, kills M3): an early `new int`
/// creates `implicit_std`, which later written `namespace std {` openings extend.
/// Because `std` is NOT all-implicit, it MUST stay in `E(K_std)`: under
/// `relocate std => :: acme`, the wrong post-image `p10w` (omitting
/// `using namespace acme;`) must be rejected (`not_verified`), the right
/// post-image `p10` (adding `using namespace acme;`) must verify, and `p10v`
/// (silent overload hijack to `std::f(long)`) must be rejected.
#[test]
fn wp251_implicit_std_extended_by_written_std_still_splits() {
    let dep = "namespace std { int abs2(int); int f(long); }\n";
    let pre = "int *p = new int;\n#include \"d.h\"\n\
               namespace std { int mine(); int f(int); }\n\
               using namespace std;\n\
               int u() { return mine() + abs2(1) + f(1); }\n";
    let post_wrong = "int *p = new int;\n#include \"d.h\"\n\
                      namespace acme { int mine(); int f(int); }\n\
                      using namespace std;\n\
                      int u() { return acme::mine() + abs2(1) + acme::f(1); }\n";
    let post_right = "int *p = new int;\n#include \"d.h\"\n\
                      namespace acme { int mine(); int f(int); }\n\
                      using namespace std;\n\
                      using namespace acme;\n\
                      int u() { return mine() + abs2(1) + f(1); }\n";
    let post_hijack = "int *p = new int;\n#include \"d.h\"\n\
                       namespace acme { int mine(); int f(int); }\n\
                       using namespace std;\n\
                       int u() { return acme::mine() + abs2(1) + f(1); }\n";

    let (out_w, rep_w) =
        wp251_run("wp251-p10w", pre, post_wrong, "relocate std => :: acme", Some(dep));
    assert_verdict(&out_w, &rep_w, "not_verified");
    let gw = groups(&rep_w);
    assert!(
        gw.iter()
            .any(|(k, n)| k == "added" && n == "<using_directive std (the part the rule leaves)>"),
        "p10w must reject missing acme part (kills M3): {gw:?}"
    );

    let (out_ok, rep_ok) =
        wp251_run("wp251-p10", pre, post_right, "relocate std => :: acme", Some(dep));
    assert_verdict(&out_ok, &rep_ok, "verified");
    assert!(groups(&rep_ok).is_empty(), "{out_ok:?}");

    let (out_v, rep_v) =
        wp251_run("wp251-p10v", pre, post_hijack, "relocate std => :: acme", Some(dep));
    assert_verdict(&out_v, &rep_v, "not_verified");
    let gv = groups(&rep_v);
    assert!(
        gv.iter()
            .any(|(k, n)| k == "added" && n == "<using_directive std (the part the rule leaves)>"),
        "p10v must reject missing acme part: {gv:?}"
    );
    assert!(gv.iter().any(|(k, n)| k == "changed" && n == "u()"), "p10v must catch hijack: {gv:?}");
}

/// WP-251 FR1 F1 own variants: other compiler triggers of `implicit_std` before a
/// written `namespace std` (`__builtin_operator_new`, `delete p`, and a global
/// `operator new` declaration) must all keep `std` in `E(K_std)` and reject wrong splits.
#[test]
fn wp251_implicit_std_other_triggers_still_split() {
    let dep = "namespace std { int abs2(int); }\n";
    let triggers = [
        ("builtin-op-new", "void *p = __builtin_operator_new(4);\n"),
        ("delete-expr", "void drop(int *p) { delete p; }\n"),
        ("global-op-new-decl", "void *operator new(decltype(sizeof(0)));\n"),
    ];
    for (tag, lead) in triggers {
        let pre = format!(
            "{lead}#include \"d.h\"\n\
             namespace std {{ int mine(); }}\n\
             using namespace std;\n\
             int u() {{ return mine() + abs2(1); }}\n"
        );
        let post_wrong = format!(
            "{lead}#include \"d.h\"\n\
             namespace acme {{ int mine(); }}\n\
             using namespace std;\n\
             int u() {{ return acme::mine() + abs2(1); }}\n"
        );
        let post_right = format!(
            "{lead}#include \"d.h\"\n\
             namespace acme {{ int mine(); }}\n\
             using namespace std;\n\
             using namespace acme;\n\
             int u() {{ return mine() + abs2(1); }}\n"
        );
        let (out_w, rep_w) = wp251_run(
            &format!("wp251-f1-{tag}-wrong"),
            &pre,
            &post_wrong,
            "relocate std => :: acme",
            Some(dep),
        );
        assert_verdict(&out_w, &rep_w, "not_verified");
        let gw = groups(&rep_w);
        assert!(
            gw.iter()
                .any(|(k, n)| k == "added"
                    && n == "<using_directive std (the part the rule leaves)>"),
            "{tag} wrong post must reject: {gw:?}"
        );

        let (out_ok, rep_ok) = wp251_run(
            &format!("wp251-f1-{tag}-right"),
            &pre,
            &post_right,
            "relocate std => :: acme",
            Some(dep),
        );
        assert_verdict(&out_ok, &rep_ok, "verified");
        assert!(groups(&rep_ok).is_empty(), "{tag}: {out_ok:?}");
    }
}

/// WP-251 FR1 F1 own variants: nested namespace inside implicit-then-written `std`,
/// reversed order (written `std` first, then `new int`), and namespace alias `namespace s = std;`
/// under `relocate std => :: acme`.
#[test]
fn wp251_implicit_std_nested_and_alias_variants() {
    let dep = "namespace std { int abs2(int); int f(long); namespace inner { int old(); } }\n";

    // 1. Nested namespace inside implicit-then-written `std` (`relocate std::inner => :: acme`).
    {
        let pre = "int *p = new int;\n#include \"d.h\"\n\
                   namespace std { namespace inner { int mine(); } }\n\
                   using namespace std::inner;\n\
                   int u() { return mine() + old(); }\n";
        let post_wrong = "int *p = new int;\n#include \"d.h\"\n\
                          namespace acme { int mine(); }\n\
                          using namespace std::inner;\n\
                          int u() { return acme::mine() + old(); }\n";
        let post_right = "int *p = new int;\n#include \"d.h\"\n\
                          namespace acme { int mine(); }\n\
                          using namespace std::inner;\n\
                          using namespace acme;\n\
                          int u() { return mine() + old(); }\n";
        let (out_wrong, rep_wrong) = wp251_run(
            "wp251-f1-nested-w",
            pre,
            post_wrong,
            "relocate std::inner => :: acme",
            Some(dep),
        );
        assert_verdict(&out_wrong, &rep_wrong, "not_verified");
        assert!(
            groups(&rep_wrong).iter().any(|(k, n)| k == "added"
                && n == "<using_directive std::inner (the part the rule leaves)>"),
            "{:?}",
            groups(&rep_wrong)
        );
        let (out_ok, rep_ok) = wp251_run(
            "wp251-f1-nested-ok",
            pre,
            post_right,
            "relocate std::inner => :: acme",
            Some(dep),
        );
        assert_verdict(&out_ok, &rep_ok, "verified");
    }

    // 2. Reversed order (written `std` first, then `new int`) + `namespace s = std;`.
    {
        let pre = "#include \"d.h\"\nnamespace std { int mine(); int f(int); }\n\
                   int *p = new int;\nusing namespace std;\nnamespace s = std;\n\
                   int u() { return mine() + s::abs2(1) + f(1); }\n";
        let post_wrong = "#include \"d.h\"\nnamespace acme { int mine(); int f(int); }\n\
                          int *p = new int;\nusing namespace std;\nnamespace s = std;\n\
                          int u() { return acme::mine() + s::abs2(1) + acme::f(1); }\n";
        let (out, report) = wp251_run(
            "wp251-f1-rev-alias-w",
            pre,
            post_wrong,
            "relocate std => :: acme",
            Some(dep),
        );
        assert_verdict(&out, &report, "not_verified");
        let gs = groups(&report);
        assert!(
            gs.iter()
                .any(|(k, n)| k == "added"
                    && n == "<using_directive std (the part the rule leaves)>"),
            "{gs:?}"
        );
        assert!(gs.iter().any(|(k, n)| k == "changed" && n == "s"), "{gs:?}");
    }

    // 3. Implicit `new int` before written `std` with `namespace s = std;` alias alone (kills M3 for aliases).
    {
        let pre = "int *p = new int;\n#include \"d.h\"\nnamespace std { int mine(); }\n\
                   namespace s = std;\nint u() { return s::mine() + s::abs2(1); }\n";
        let post_wrong = "int *p = new int;\n#include \"d.h\"\nnamespace acme { int mine(); }\n\
                          namespace s = std;\nint u() { return acme::mine() + s::abs2(1); }\n";
        let (out, report) =
            wp251_run("wp251-f1-alias-w", pre, post_wrong, "relocate std => :: acme", Some(dep));
        assert_verdict(&out, &report, "not_verified");
        assert!(
            groups(&report).iter().any(|(k, n)| k == "changed" && n == "s"),
            "alias s must reject missing acme part: {:?}",
            groups(&report)
        );
    }
}

/// WP-251 FR1 F2 (review-251 `p08a`): host-independent `AArch64` CLI verify test using
/// explicit `--target=aarch64-unknown-linux-gnu` and a self-contained read-only `dep/d.h`
/// (no `<cstdlib>`), pinning `sizeof(__builtin_va_list) == 32`. Kills M1 on every host arch.
#[test]
fn wp251_host_independent_aarch64_using_namespace_std_verifies() {
    let dep = "namespace std { int abs(int); }\n";
    let pre = "#include \"d.h\"\n\
               static_assert(sizeof(__builtin_va_list) == 32);\n\
               using namespace std;\n\
               namespace s = std;\n\
               namespace legacy { int g() { return abs(-1) + s::abs(1); } }\n";
    let post = "#include \"d.h\"\n\
                static_assert(sizeof(__builtin_va_list) == 32);\n\
                using namespace std;\n\
                namespace s = std;\n\
                namespace acme { int g() { return abs(-1) + s::abs(1); } }\n";
    let (out, report) = wp251_run_flags(
        "wp251-p08a-aarch64",
        pre,
        post,
        "relocate legacy => :: acme",
        Some(dep),
        "--target=aarch64-unknown-linux-gnu",
    );
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0]);
    assert!(groups(&report).is_empty(), "{out:?}");
}

/// WP-251 FR1 F2 (review-251 `p08x`): host-independent `x86_64` CLI verify test using
/// explicit `--target=x86_64-unknown-linux-gnu` and a self-contained read-only `dep/d.h`,
/// pinning `sizeof(__builtin_va_list) == 24`.
#[test]
fn wp251_host_independent_x86_64_using_namespace_std_verifies() {
    let dep = "namespace std { int abs(int); }\n";
    let pre = "#include \"d.h\"\n\
               static_assert(sizeof(__builtin_va_list) == 24);\n\
               using namespace std;\n\
               namespace s = std;\n\
               namespace legacy { int g() { return abs(-1) + s::abs(1); } }\n";
    let post = "#include \"d.h\"\n\
                static_assert(sizeof(__builtin_va_list) == 24);\n\
                using namespace std;\n\
                namespace s = std;\n\
                namespace acme { int g() { return abs(-1) + s::abs(1); } }\n";
    let (out, report) = wp251_run_flags(
        "wp251-p08x-x86_64",
        pre,
        post,
        "relocate legacy => :: acme",
        Some(dep),
        "--target=x86_64-unknown-linux-gnu",
    );
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0]);
    assert!(groups(&report).is_empty(), "{out:?}");
}

// ----- WP-261: namespace opening attributes in a split namespace --------------------
// Design `docs/design/notes/261-view-attributes.md`; the sources are its probes
// (`docs/design/notes/261-cxx/probes/`), each checked with clang++-19 there
// (`clang.txt`). Rule `relocate legacy => :: acme` unless said; `dep/d.h` is read-only.

/// `slip verify` over the translation units `tus` (`(file, extra flags)`), the files
/// `files` (`(name, pre, post)`) and an optional read-only `dep/d.h`, under `rule`.
fn wp261_run(
    name: &str,
    files: &[(&str, &str, &str)],
    tus: &[(&str, &str)],
    rule: &str,
    dep: Option<&str>,
) -> (Out, Value) {
    let f = Fixture::new(name);
    for (file, pre, post) in files {
        f.write(&format!("s/{file}"), pre);
        f.write(&format!("post/{file}"), post);
    }
    let dir = Fixture::text(&f.path("s"));
    let mut dargs_ro: Vec<String> = Vec::new();
    let inc = match dep {
        Some(src) => {
            f.write("dep/d.h", src);
            let d = Fixture::text(&f.path("dep"));
            dargs_ro = vec!["--readonly".to_owned(), d.clone()];
            format!("-I{d} ")
        }
        None => String::new(),
    };
    let entries: Vec<String> = tus
        .iter()
        .map(|(tu, flags)| {
            let flags = if flags.is_empty() { String::new() } else { format!("{flags} ") };
            format!(
                "{{\"directory\": \"{dir}\", \"file\": \"{tu}\", \"command\": \"clang++ \
                 -std=c++20 {flags}{inc}-c {tu}\"}}"
            )
        })
        .collect();
    f.write("cdb.json", &format!("[{}]\n", entries.join(",\n")));
    let plan = f.parse();
    f.write("reloc.txt", &format!("{rule}\n"));
    let mut s = Vec::new();
    let img = image(&f, &mut s);
    let mut dargs =
        vec!["declare", "--plan", &plan, "--store", "store", "--from", "reloc.txt", "--out"];
    dargs.extend(["d.decl", "--owned", "s"]);
    dargs.extend(dargs_ro.iter().map(String::as_str));
    dargs.extend(img.iter().copied());
    let decl_out = f.slip(&dargs);
    assert_eq!(decl_out.code(), Some(0), "declare failed for {name}: {decl_out:?}");
    let mut vargs = img;
    vargs.extend(["--declared", "d.decl", "--locate", "64"]);
    f.verify_report(&plan, &vargs)
}

/// [`wp261_run`] over one `m.cpp` with no extra flag, rule `relocate legacy => :: acme`.
fn wp261_one(name: &str, pre: &str, post: &str, dep: Option<&str>) -> (Out, Value) {
    wp261_run(name, &[("m.cpp", pre, post)], &[("m.cpp", "")], "relocate legacy => :: acme", dep)
}

/// [`wp261_one`] must verify with no finding.
fn wp261_verifies(name: &str, pre: &str, post: &str, dep: Option<&str>) {
    let (out, report) = wp261_one(name, pre, post, dep);
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0]);
    assert!(groups(&report).is_empty(), "{out:?}");
}

/// An anonymous union's other member gets a new name: that indirect field is
/// lost and added, and the one the function reads is no finding.
#[test]
fn wp532_anonymous_union_field_rename_changes_the_indirect_field() {
    let pre = "namespace other { static union { int i; long l; }; }\n\
               int read() { return other::i; }\n\
               namespace legacy { void moved() {} }\n";
    let post = pre.replace("long l", "long k").replace("namespace legacy", "namespace acme");
    let (out, report) = wp261_one("wp532-field", pre, &post, None);
    assert_verdict(&out, &report, "not_verified");
    let rows = groups(&report);
    for row in [("removed", "other::l"), ("added", "other::k")] {
        assert!(rows.contains(&(row.0.to_owned(), row.1.to_owned())), "{row:?}: {rows:?}");
    }
    assert!(!rows.iter().any(|(_, name)| name == "other::i"), "{rows:?}");
}

/// WP-318 reads the binding reached before a failed partial match.
#[test]
fn wp318_verify_compares_complete_failed_matches() {
    let pre = include_str!("../../../tests/common/wp318_failed_lookup.cpp");
    let post = pre.replacen("namespace legacy", "namespace acme", 1);
    let rebound = post.replacen("struct X : A", "struct X : B", 1);
    let proof = Fixture::scratch("wp318-failed-match-clang");
    for (side, source) in [("pre", pre), ("post", &post), ("rebound", &rebound)] {
        let path = proof.join(format!("{side}.cpp"));
        std::fs::write(&path, source).unwrap();
        let mut clang = oracle::oracle().compile();
        clang.env("TMPDIR", proof.path()).args(["-std=c++20", "-fsyntax-only"]).arg(path);
        let out = run_bounded(clang);
        assert_eq!(out.code(), Some(0), "{side}: {out:?}");
    }

    // `Void<typename T::last>` stands behind the argument that failed, and has no
    // account (Kiln WP-5745), so the right image is accepted by outcome only.
    let (out, report) = wp261_one("wp318-failed-match-move", pre, &post, None);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(u64_at(get(&report, "observers"), "mismatch"), 1, "{out:?}");
    assert_eq!(out.value("mismatch verified_by_outcome"), Some("1"), "{out:?}");
    let (out, report) = wp261_one("wp318-failed-match-rebound", pre, &rebound, None);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0]);
    let findings = groups(&report);
    let groups: Vec<_> =
        findings.iter().map(|(kind, name)| (kind.as_str(), name.as_str())).collect();
    assert_eq!(
        groups,
        [
            ("changed", "legacy::X"),
            (
                "derived_indeterminate",
                "bindings in the match of legacy::Select<type-parameter-0-0, void, void> for <legacy::X, void, void>",
            ),
        ],
        "{out:?}"
    );
}

/// The dependency opening of probes t01 to t03: `visibility("default")` on `legacy`.
const WP261_DEP_VIS: &str =
    "namespace legacy __attribute__((__visibility__(\"default\"))) { int abs2(int); }\n";

/// WP-261 r5 (design t01; WP-251 re-check b W1): the read-only opening of a split
/// namespace carries `visibility("default")`, the owned one nothing. Was `added legacy`
/// (the view unit held every opening's attributes); killed by mutant M1.
#[test]
fn wp261_r5_readonly_opening_visibility() {
    let pre = "#include \"d.h\"\nnamespace legacy { int mine(); }\nusing namespace legacy;\n\
               int u() { return mine() + abs2(1); }\n";
    let post = "#include \"d.h\"\nnamespace acme { int mine(); }\nusing namespace legacy;\n\
                using namespace acme;\nint u() { return mine() + abs2(1); }\n";
    wp261_verifies("wp261-r5", pre, post, Some(WP261_DEP_VIS));
}

/// WP-261 r6 (design t02): both openings carry the attribute, kept on the move. Was
/// `changed legacy`; killed by mutant M1.
#[test]
fn wp261_r6_both_openings_visibility() {
    let pre = "#include \"d.h\"\nnamespace legacy __attribute__((__visibility__(\"default\"))) \
               { int mine(); }\nusing namespace legacy;\nint u() { return mine() + abs2(1); }\n";
    let post = "#include \"d.h\"\nnamespace acme __attribute__((__visibility__(\"default\"))) \
                { int mine(); }\nusing namespace legacy;\nusing namespace acme;\n\
                int u() { return mine() + abs2(1); }\n";
    wp261_verifies("wp261-r6", pre, post, Some(WP261_DEP_VIS));
}

/// WP-261 t03: the owned opening's `visibility("hidden")` is kept on the move (clang++-19:
/// `mine` HIDDEN on both sides). Was `changed legacy`, WP-140's stated limit; killed by
/// mutant M1.
#[test]
fn wp261_hidden_opening_kept_on_move() {
    let pre = "#include \"d.h\"\nnamespace legacy __attribute__((visibility(\"hidden\"))) \
               { int mine() { return 1; } }\nusing namespace legacy;\n\
               int u() { return mine() + abs2(1); }\n";
    let post = "#include \"d.h\"\nnamespace acme __attribute__((visibility(\"hidden\"))) \
                { int mine() { return 1; } }\nusing namespace legacy;\nusing namespace acme;\n\
                int u() { return mine() + abs2(1); }\n";
    wp261_verifies("wp261-t03", pre, post, Some(WP261_DEP_VIS));
}

/// WP-261 r1 (design s-r1): libstdc++'s `std` openings all carry
/// `_GLIBCXX_VISIBILITY(default)`; `relocate std => :: acme` of an owned `std` opening.
/// Was `added std`; killed by mutant M1.
#[test]
fn wp261_libstdcxx_relocate_std_initializer_list() {
    let pre = "#include <initializer_list>\nnamespace std { int mine(std::initializer_list<int> \
               l) { return (int)l.size(); } }\nusing namespace std;\n\
               int u() { return mine({1, 2}); }\n";
    let post = "#include <initializer_list>\nnamespace acme { int mine(std::initializer_list<int> \
                l) { return (int)l.size(); } }\nusing namespace std;\nusing namespace acme;\n\
                int u() { return mine({1, 2}); }\n";
    let (out, report) = wp261_run(
        "wp261-s-r1",
        &[("m.cpp", pre, post)],
        &[("m.cpp", "")],
        "relocate std => :: acme",
        None,
    );
    assert_verdict(&out, &report, "verified");
    assert!(groups(&report).is_empty(), "{out:?}");
}

/// WP-261 r2 (design s-r2): the same with `<compare>`, whose
/// `__compare` bodies name `_Fp_fmt` in a `using enum` (WP-620).
#[test]
fn wp261_libstdcxx_relocate_std_compare() {
    let pre = "#include <compare>\nnamespace std { int mine(); }\nusing namespace std;\n\
               int u() { return mine(); }\n";
    let post = "#include <compare>\nnamespace acme { int mine(); }\nusing namespace std;\n\
                using namespace acme;\nint u() { return mine(); }\n";
    for std in ["-std=c++20", "-std=c++23"] {
        let (out, report) = wp261_run(
            &format!("wp261-s-r2-{}", &std[8..]),
            &[("m.cpp", pre, post)],
            &[("m.cpp", std)],
            "relocate std => :: acme",
            None,
        );
        assert_verdict(&out, &report, "verified");
        assert!(groups(&report).is_empty(), "{std}: {out:?}");
    }
}

/// WP-261 t05: the dependency's and the moved opening are both `[[deprecated("old")]]`
/// (clang++-19: one warning on each side). Was `changed legacy` (availability written per
/// opening); killed by mutant M2.
#[test]
fn wp261_deprecated_both_parts_kept() {
    let dep = "namespace [[deprecated(\"old\")]] legacy { int abs2(int); }\n";
    let pre = "#include \"d.h\"\nnamespace [[deprecated(\"old\")]] legacy { int mine(); }\n\
               int u() { return legacy::mine(); }\n";
    let post = "#include \"d.h\"\nnamespace [[deprecated(\"old\")]] acme { int mine(); }\n\
                int u() { return acme::mine(); }\n";
    wp261_verifies("wp261-t05", pre, post, Some(dep));
}

/// WP-261 t04 (guard): a tagged inline namespace split, the tag written on the moved
/// part's first opening (clang++-19: `_ZN6legacy2v14mineEv` -> `_ZN4acme2v14mineEv`).
#[test]
fn wp261_abi_tag_on_moved_first_opening() {
    let dep = "struct __attribute__((abi_tag(\"T1\"))) X {};\nnamespace legacy { inline \
               namespace v1 __attribute__((abi_tag(\"T1\"))) { X dep(); } }\n";
    let pre = "#include \"d.h\"\nnamespace legacy { inline namespace v1 { X mine() { return {}; \
               } } }\nint u() { legacy::mine(); legacy::dep(); return 0; }\n";
    let post = "#include \"d.h\"\nnamespace acme { inline namespace v1 \
                __attribute__((abi_tag(\"T1\"))) { X mine() { return {}; } } }\n\
                int u() { acme::mine(); legacy::dep(); return 0; }\n";
    wp261_verifies("wp261-t04", pre, post, Some(dep));
}

/// WP-261 t06 (guard, V1): the moved part of an inline namespace stays inline.
#[test]
fn wp261_inline_kept() {
    let dep = "namespace legacy { inline namespace v1 { int dep(); } }\n";
    let pre = "#include \"d.h\"\nnamespace legacy { namespace v1 { int mine(int); } int \
               mine(long); }\nint u() { return legacy::mine(1); }\n";
    let post = "#include \"d.h\"\nnamespace acme { inline namespace v1 { int mine(int); } int \
                mine(long); }\nint u() { return acme::mine(1); }\n";
    wp261_verifies("wp261-t06", pre, post, Some(dep));
}

/// WP-261 t07 (guard, V2): the moved opening stays in its `extern "C"` block.
#[test]
fn wp261_extern_c_kept() {
    let dep = "namespace legacy { int abs2(int); }\n";
    let pre = "#include \"d.h\"\nextern \"C\" { namespace legacy { int mine(int); } }\n\
               int u() { return legacy::mine(1); }\n";
    let post = "#include \"d.h\"\nextern \"C\" { namespace acme { int mine(int); } }\n\
                int u() { return acme::mine(1); }\n";
    wp261_verifies("wp261-t07", pre, post, Some(dep));
}

/// WP-261 t08 (guard, V5): the moved opening stays under `#pragma GCC visibility`.
#[test]
fn wp261_pragma_visibility_kept() {
    let dep = "namespace legacy { int abs2(int); }\n";
    let pre = "#include \"d.h\"\n#pragma GCC visibility push(hidden)\nnamespace legacy { int \
               mine() { return 1; } }\n#pragma GCC visibility pop\n\
               int u() { return legacy::mine(); }\n";
    let post = "#include \"d.h\"\n#pragma GCC visibility push(hidden)\nnamespace acme { int \
                mine() { return 1; } }\n#pragma GCC visibility pop\n\
                int u() { return acme::mine(); }\n";
    wp261_verifies("wp261-t08", pre, post, Some(dep));
}

/// WP-261 V7, Kiln request K3 (design 261 §6): clang++-19 ignores `[[maybe_unused]]`,
/// `__attribute__((unused))` and unknown attributes on a namespace with a warning, and
/// the split verifies (the two images bind alike, design `clang.txt` k01; re-checked by
/// WP-270 with clang++-19 `-c` and `nm`: `u` calls `legacy::mine` before and
/// `acme::mine` after, `legacy::abs2` in both). Until Kiln WP-4169 (K3, at the pin since
/// WP-270) Kiln kept them, so Slip answered `added legacy`, a false rejection that
/// failed closed. Kiln now drops them as clang does, and the split verifies.
#[test]
fn wp261_k3_ignored_namespace_attributes_verify() {
    let dep = "#pragma clang diagnostic ignored \"-Wattributes\"\n\
               #pragma clang diagnostic ignored \"-Wunknown-attributes\"\n\
               namespace [[maybe_unused]] legacy { int abs2(int); }\n\
               namespace [[vendor::thing]] legacy { int abs3(int); }\n\
               namespace legacy __attribute__((unused)) { int abs4(int); }\n\
               namespace legacy __attribute__((some_unknown_thing)) { int abs5(int); }\n";
    let pre = "#include \"d.h\"\nnamespace legacy { int mine(); }\nusing namespace legacy;\n\
               int u() { return mine() + abs2(1); }\n";
    let post = "#include \"d.h\"\nnamespace acme { int mine(); }\nusing namespace legacy;\n\
                using namespace acme;\nint u() { return mine() + abs2(1); }\n";
    let (out, report) = wp261_one("wp261-k01", pre, post, Some(dep));
    assert_verdict(&out, &report, "verified");
    assert!(groups(&report).is_empty(), "{out:?}");
}

/// WP-261 V3 (design 261 §4): the moved part of a module's namespace loses the `export`
/// of its empty opening, which made the name visible to importers (clang++-19: the
/// interface compiles, `import m; using namespace acme;` does not). Rejected without a
/// Kiln record (K-export is not needed): `changed legacy`. The right image verifies.
#[test]
fn wp261_v3_export_of_namespace_lost() {
    let pre =
        "export module m;\nexport namespace legacy { }\nnamespace legacy { int internal(); }\n";
    let wrong = "export module m;\nnamespace acme { }\nnamespace acme { int internal(); }\n";
    let right = "export module m;\nexport namespace acme { }\nnamespace acme { int internal(); }\n";
    let rule = "relocate legacy => :: acme";
    let (out, report) =
        wp261_run("wp261-v3-wrong", &[("m.cppm", pre, wrong)], &[("m.cppm", "")], rule, None);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(groups(&report), [("changed".to_owned(), "legacy".to_owned())], "{out:?}");
    let (out, report) =
        wp261_run("wp261-v3-right", &[("m.cppm", pre, right)], &[("m.cppm", "")], rule, None);
    assert_verdict(&out, &report, "verified");
    assert!(groups(&report).is_empty(), "{out:?}");
}

/// WP-261 N2, WP-251 re-check b `q02a`: on aarch64, `new int` makes the implicit `std`
/// first, then an owned-only `std` and no read-only `std`; `relocate std => :: acme`.
/// Code before WP-251 rejected it falsely.
#[test]
fn wp261_n2_q02a_aarch64_new_then_owned_only_std_verifies() {
    let pre = "int *p = new int;\nnamespace std { int mine(); }\nusing namespace std;\n\
               int u() { return mine(); }\n";
    let post = "int *p = new int;\nnamespace acme { int mine(); }\nusing namespace acme;\n\
                int u() { return mine(); }\n";
    let (out, report) = wp261_run(
        "wp261-q02a",
        &[("m.cpp", pre, post)],
        &[("m.cpp", "--target=aarch64-unknown-linux-gnu")],
        "relocate std => :: acme",
        None,
    );
    assert_verdict(&out, &report, "verified");
    assert!(groups(&report).is_empty(), "{out:?}");
}

/// WP-261 N2, WP-251 re-check b `q01w`: an aarch64 TU with `new int` and an `x86_64` TU,
/// both including a read-only `std` and an owned `o.h` whose `std` opening moves to
/// `acme`. The wrong post leaves `a.cpp`'s `using namespace std;` without the moved part
/// (`acme::mine()` qualified instead), which WP-251's mutants M3/M5 accepted. It is
/// rejected by the directive's part. The right post (`q01`: `a.cpp` adds
/// `using namespace acme;`) verifies.
#[test]
fn wp261_n2_q01w_cross_tu_wrong_post_rejected() {
    let dep = "namespace std { int abs2(int); }\n";
    let a_pre = "int *p = new int;\n#include \"d.h\"\n#include \"o.h\"\nusing namespace std;\n\
                 int ua() { return mine() + abs2(1); }\n";
    let a_post = "int *p = new int;\n#include \"d.h\"\n#include \"o.h\"\nusing namespace std;\n\
                  int ua() { return acme::mine() + abs2(1); }\n";
    let b_pre = "#include \"d.h\"\n#include \"o.h\"\nusing namespace std;\n\
                 int ub() { return mine() + abs2(2); }\n";
    let b_post = "#include \"d.h\"\n#include \"o.h\"\nusing namespace std;\n\
                  using namespace acme;\nint ub() { return mine() + abs2(2); }\n";
    let a_right = "int *p = new int;\n#include \"d.h\"\n#include \"o.h\"\n\
                   using namespace std;\nusing namespace acme;\n\
                   int ua() { return mine() + abs2(1); }\n";
    let run = |name: &str, a_post: &str| {
        wp261_run(
            name,
            &[
                ("a.cpp", a_pre, a_post),
                ("b.cpp", b_pre, b_post),
                ("o.h", "namespace std { int mine(); }\n", "namespace acme { int mine(); }\n"),
            ],
            &[
                ("a.cpp", "--target=aarch64-unknown-linux-gnu"),
                ("b.cpp", "--target=x86_64-unknown-linux-gnu"),
            ],
            "relocate std => :: acme",
            Some(dep),
        )
    };
    let (out, report) = run("wp261-q01w", a_post);
    assert_verdict(&out, &report, "not_verified");
    let part = "<using_directive std (the part the rule leaves)>";
    assert!(groups(&report).contains(&("added".to_owned(), part.to_owned())), "{out:?}");
    let (out, report) = run("wp261-q01", a_right);
    assert_verdict(&out, &report, "verified");
    assert!(groups(&report).is_empty(), "{out:?}");
}

/// WP-268 N-1 (review-probes/261 `p11-r5-type-visibility`): the read-only opening carries
/// `__type_visibility__("default")` (libc++'s `namespace _LIBCPP_TYPE_VISIBILITY_DEFAULT std`
/// shape), the owned opening nothing. Must verify; killed by mutant M6 (`TYPE_VISIBILITY`
/// dropped from `OPENING_SCOPED`).
#[test]
fn wp261_r5_type_visibility_readonly_opening() {
    let dep =
        "namespace legacy __attribute__((__type_visibility__(\"default\"))) { int abs2(int); }\n";
    let pre = "#include \"d.h\"\nnamespace legacy { int mine(); }\nusing namespace legacy;\n\
               int u() { return mine() + abs2(1); }\n";
    let post = "#include \"d.h\"\nnamespace acme { int mine(); }\nusing namespace legacy;\n\
                using namespace acme;\nint u() { return mine() + abs2(1); }\n";
    wp261_verifies("wp268-p11-r5-tv", pre, post, Some(dep));
}

/// WP-268 N-1 (review-probes/261 `p12-tv-owned-kept`): `type_visibility("default")` on the
/// moved owned opening, kept on the move, with a plain read-only opening. Must verify; killed
/// by mutant M6 (`TYPE_VISIBILITY` dropped from `OPENING_SCOPED`).
#[test]
fn wp261_type_visibility_kept_on_move() {
    let dep = "namespace legacy { int abs2(int); }\n";
    let pre = "#include \"d.h\"\nnamespace legacy __attribute__((type_visibility(\"default\"))) \
               { int mine(); }\nusing namespace legacy;\nint u() { return mine() + abs2(1); }\n";
    let post = "#include \"d.h\"\nnamespace acme __attribute__((type_visibility(\"default\"))) \
                { int mine(); }\nusing namespace legacy;\nusing namespace acme;\n\
                int u() { return mine() + abs2(1); }\n";
    wp261_verifies("wp268-p12-tv-kept", pre, post, Some(dep));
}

/// WP-268 N-2 (review-probes/261 `p4-deprecated-reordered`, clang proof `cxx/e2.cpp`):
/// namespace deprecation is digested as a set over openings, while clang++-19 warns from the
/// latest opening before each use (0 warnings in pre, 1 in post). Plain compilation verifies
/// (diagnostics only); see [`wp268_p4_deprecated_reordered_werror_not_parsed`] for the
/// `-Werror=deprecated-declarations` fail-closed half of the pair.
#[test]
fn wp268_p4_deprecated_reordered_plain_verifies() {
    let pre = "namespace [[deprecated(\"old\")]] legacy { int a() { return 1; } }\n\
               namespace legacy { int b() { return 2; } }\n\
               int u() { return legacy::b(); }\n";
    let post = "namespace acme { int a() { return 1; } }\n\
                namespace [[deprecated(\"old\")]] acme { int b() { return 2; } }\n\
                int u() { return acme::b(); }\n";
    wp261_verifies("wp268-p4-plain", pre, post, None);
}

/// WP-268 N-2 (review-probes/261 `p4-deprecated-reordered` with
/// `-Werror=deprecated-declarations`): when the deprecation warning is promoted to an error,
/// Kiln rejects the post-image and verify fails closed as `not_parsed`.
#[test]
fn wp268_p4_deprecated_reordered_werror_not_parsed() {
    let pre = "namespace [[deprecated(\"old\")]] legacy { int a() { return 1; } }\n\
               namespace legacy { int b() { return 2; } }\n\
               int u() { return legacy::b(); }\n";
    let post = "namespace acme { int a() { return 1; } }\n\
                namespace [[deprecated(\"old\")]] acme { int b() { return 2; } }\n\
                int u() { return acme::b(); }\n";
    let (out, report) = wp261_run(
        "wp268-p4-werror",
        &[("m.cpp", pre, post)],
        &[("m.cpp", "-Werror=deprecated-declarations")],
        "relocate legacy => :: acme",
        None,
    );
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 0, 1, 0, 0, 0], "{out:?}");
    assert!(out.stderr.contains("slip: not_parsed: "), "{out:?}");
}

/// WP-268 N-2 (review-probes/261 `p5-unavailable-reordered`): `__attribute__((unavailable))`
/// moved from the first opening to the second (latest before the use). Both clang++-19 and
/// Kiln reject the post-image, so verify fails closed as `not_parsed`.
#[test]
fn wp268_p5_unavailable_reordered_not_parsed() {
    let pre = "namespace legacy __attribute__((unavailable(\"old\"))) { int a() { return 1; } }\n\
               namespace legacy { int b() { return 2; } }\n\
               int u() { return legacy::b(); }\n";
    let post = "namespace acme { int a() { return 1; } }\n\
                namespace acme __attribute__((unavailable(\"old\"))) { int b() { return 2; } }\n\
                int u() { return acme::b(); }\n";
    let (out, report) = wp261_one("wp268-p5-unavail", pre, post, None);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 0, 1, 0, 0, 0], "{out:?}");
    assert!(out.stderr.contains("slip: not_parsed: "), "{out:?}");
}

/// WP-268 variant probe: `p11` shape with `visibility("hidden")` on the read-only opening,
/// owned opening plain. Must verify; killed by mutant M1.
#[test]
fn wp268_r5_readonly_opening_visibility_hidden() {
    let dep = "namespace legacy __attribute__((visibility(\"hidden\"))) { int abs2(int); }\n";
    let pre = "#include \"d.h\"\nnamespace legacy { int mine(); }\nusing namespace legacy;\n\
               int u() { return mine() + abs2(1); }\n";
    let post = "#include \"d.h\"\nnamespace acme { int mine(); }\nusing namespace legacy;\n\
                using namespace acme;\nint u() { return mine() + abs2(1); }\n";
    wp261_verifies("wp268-v-p11-vis-hidden", pre, post, Some(dep));
}

/// WP-268 variant probe: `p11` shape with `type_visibility("hidden")` on the read-only
/// opening, owned opening plain. Must verify; killed by mutant M6.
#[test]
fn wp268_r5_readonly_opening_type_visibility_hidden() {
    let dep = "namespace legacy __attribute__((type_visibility(\"hidden\"))) { int abs2(int); }\n";
    let pre = "#include \"d.h\"\nnamespace legacy { int mine(); }\nusing namespace legacy;\n\
               int u() { return mine() + abs2(1); }\n";
    let post = "#include \"d.h\"\nnamespace acme { int mine(); }\nusing namespace legacy;\n\
                using namespace acme;\nint u() { return mine() + abs2(1); }\n";
    wp261_verifies("wp268-v-p11-tv-hidden", pre, post, Some(dep));
}

/// WP-268 variant probe: `p12` shape with `visibility("hidden")` kept on the moved opening
/// and a plain read-only opening. Must verify; killed by mutant M1.
#[test]
fn wp268_visibility_hidden_kept_on_move_plain_dep() {
    let dep = "namespace legacy { int abs2(int); }\n";
    let pre = "#include \"d.h\"\nnamespace legacy __attribute__((visibility(\"hidden\"))) \
               { int mine() { return 1; } }\nusing namespace legacy;\n\
               int u() { return mine() + abs2(1); }\n";
    let post = "#include \"d.h\"\nnamespace acme __attribute__((visibility(\"hidden\"))) \
                { int mine() { return 1; } }\nusing namespace legacy;\nusing namespace acme;\n\
                int u() { return mine() + abs2(1); }\n";
    wp261_verifies("wp268-v-p12-vis-hidden", pre, post, Some(dep));
}

/// WP-268 variant probe: `p12` shape with `type_visibility("hidden")` kept on the moved
/// opening and a plain read-only opening. Must verify; killed by mutant M6.
#[test]
fn wp268_type_visibility_hidden_kept_on_move() {
    let dep = "namespace legacy { int abs2(int); }\n";
    let pre = "#include \"d.h\"\nnamespace legacy __attribute__((type_visibility(\"hidden\"))) \
               { int mine(); }\nusing namespace legacy;\nint u() { return mine() + abs2(1); }\n";
    let post = "#include \"d.h\"\nnamespace acme __attribute__((type_visibility(\"hidden\"))) \
                { int mine(); }\nusing namespace legacy;\nusing namespace acme;\n\
                int u() { return mine() + abs2(1); }\n";
    wp261_verifies("wp268-v-p12-tv-hidden", pre, post, Some(dep));
}

/// WP-268 variant probe: `p11` shape with `type_visibility("default")` expanded through a
/// libc++-style macro on the read-only opening. Must verify; killed by mutant M6.
#[test]
fn wp268_r5_type_visibility_via_macro() {
    let dep = "#define LIBCPP_TYPE_VIS __attribute__((__type_visibility__(\"default\")))\n\
               namespace LIBCPP_TYPE_VIS legacy { int abs2(int); }\n";
    let pre = "#include \"d.h\"\nnamespace legacy { int mine(); }\nusing namespace legacy;\n\
               int u() { return mine() + abs2(1); }\n";
    let post = "#include \"d.h\"\nnamespace acme { int mine(); }\nusing namespace legacy;\n\
                using namespace acme;\nint u() { return mine() + abs2(1); }\n";
    wp261_verifies("wp268-v-p11-tv-macro", pre, post, Some(dep));
}

/// WP-268 variant probe: `p12` shape with `type_visibility("default")` expanded through a
/// macro on the moved opening, kept on the move. Must verify; killed by mutant M6.
#[test]
fn wp268_type_visibility_kept_on_move_via_macro() {
    let dep = "namespace legacy { int abs2(int); }\n";
    let pre = "#include \"d.h\"\n\
               #define TYPE_VIS __attribute__((type_visibility(\"default\")))\n\
               namespace TYPE_VIS legacy { int mine(); }\nusing namespace legacy;\n\
               int u() { return mine() + abs2(1); }\n";
    let post = "#include \"d.h\"\n\
                #define TYPE_VIS __attribute__((type_visibility(\"default\")))\n\
                namespace TYPE_VIS acme { int mine(); }\nusing namespace legacy;\n\
                using namespace acme;\nint u() { return mine() + abs2(1); }\n";
    wp261_verifies("wp268-v-p12-tv-macro", pre, post, Some(dep));
}

/// WP-268 variant probe: `p11` (read-only opening) and `p12` (moved opening kept) shapes with
/// `visibility("hidden")` expanded through a macro. Both must verify; killed by mutant M1.
#[test]
fn wp268_visibility_hidden_via_macro() {
    let dep_p11 = "#define VIS_HIDDEN __attribute__((visibility(\"hidden\")))\n\
                   namespace VIS_HIDDEN legacy { int abs2(int); }\n";
    let pre_p11 = "#include \"d.h\"\nnamespace legacy { int mine(); }\nusing namespace legacy;\n\
                   int u() { return mine() + abs2(1); }\n";
    let post_p11 = "#include \"d.h\"\nnamespace acme { int mine(); }\nusing namespace legacy;\n\
                    using namespace acme;\nint u() { return mine() + abs2(1); }\n";
    wp261_verifies("wp268-v-p11-vis-hidden-macro", pre_p11, post_p11, Some(dep_p11));

    let dep_p12 = "namespace legacy { int abs2(int); }\n";
    let pre_p12 = "#include \"d.h\"\n\
                   #define VIS_HIDDEN __attribute__((visibility(\"hidden\")))\n\
                   namespace VIS_HIDDEN legacy { int mine() { return 1; } }\n\
                   using namespace legacy;\nint u() { return mine() + abs2(1); }\n";
    let post_p12 = "#include \"d.h\"\n\
                    #define VIS_HIDDEN __attribute__((visibility(\"hidden\")))\n\
                    namespace VIS_HIDDEN acme { int mine() { return 1; } }\n\
                    using namespace legacy;\nusing namespace acme;\n\
                    int u() { return mine() + abs2(1); }\n";
    wp261_verifies("wp268-v-p12-vis-hidden-macro", pre_p12, post_p12, Some(dep_p12));
}

fn wp268_not_parsed(out: &Out, report: &Value, diagnostic: &str) -> Result<(), String> {
    let suffix = format!(": {diagnostic}");
    let verdict = str_at(report, "verdict");
    let counts = states(report);
    if out.code() == Some(1)
        && verdict == "not_verified"
        && out.last_line() == "verdict not verified"
        && counts == [0, 0, 0, 1, 0, 0, 0]
        && out
            .stderr
            .lines()
            .any(|line| line.starts_with("slip: not_parsed: ") && line.ends_with(&suffix))
    {
        return Ok(());
    }
    Err(format!(
        "expected post-image diagnostic {diagnostic:?}, got verdict {verdict}, states {counts:?}, {out:?}"
    ))
}

// WP-4306 and WP-4308 now preserve these attributes in Kiln. Until Slip
// classifies the new AttrKind, each observer fails closed for that unit.
fn wp291_unaccounted_attr(out: &Out, report: &Value, unit: &str) {
    wp291_expect_unaccounted_attr(out, report, &[("indeterminate", unit)]).unwrap();
}

/// A located side whose first cause is `unaccounted AttrNode/kind` and
/// whose other causes, which `what` lists after it (WP-341), are the
/// attribute's own: `AttrNode/a`, then `AttrNode/b` where the attribute
/// has a second argument, `AttrNode/flags` before them where it has
/// flags. `tests/every-cause.txt` pins each test's exact list.
fn attr_kind_first(line: &str) -> bool {
    const OWN: [&str; 3] =
        ["unaccounted AttrNode/flags", "unaccounted AttrNode/a", "unaccounted AttrNode/b"];
    line.split_once(" unaccounted AttrNode/kind; ").is_some_and(|(_, rest)| {
        let rest: Vec<&str> = rest.split("; ").collect();
        rest.contains(&OWN[1])
            && rest.iter().all(|cause| OWN.contains(cause))
            && rest.is_sorted_by_key(|cause| OWN.iter().position(|own| own == cause))
    })
}

fn wp291_expect_unaccounted_attr(
    out: &Out,
    report: &Value,
    expected: &[(&str, &str)],
) -> Result<(), String> {
    let actual = groups(report);
    if out.code() == Some(1)
        && str_at(report, "verdict") == "not_verified"
        && out.last_line() == "verdict not verified"
        && states(report) == [0, 0, 1, 0, 0, 0, 0]
        && actual
            .iter()
            .map(|(kind, name)| (kind.as_str(), name.as_str()))
            .eq(expected.iter().copied())
        && out.stdout.lines().any(attr_kind_first)
    {
        Ok(())
    } else {
        Err(format!("expected unaccounted AttrNode/kind in {expected:?}; got {actual:?}, {out:?}"))
    }
}

/// WP-268 FR1 WA-1 (`review-probes/268` `a01`): on `--target=aarch64-linux-android30` (a
/// target Kiln accepts), `availability(android, unavailable)` reordered onto the latest
/// opening before the use causes `clang++-19` to reject `post` (`error: 'acme' is unavailable:
/// not available on Android`), while Kiln drops `availability(...)` silently (KR22) and Slip
/// returns `verified` today. Must NOT verify once KR22 lands.
#[test]
fn wp268_fr1_a01_android_availability_unavailable_reordered() {
    let pre = "namespace legacy __attribute__((availability(android, unavailable))) \
               { int a() { return 1; } }\n\
               namespace legacy { int b() { return 2; } }\n\
               int u() { return legacy::b(); }\n";
    let post = "namespace acme { int a() { return 1; } }\n\
                namespace acme __attribute__((availability(android, unavailable))) \
                { int b() { return 2; } }\n\
                int u() { return acme::b(); }\n";
    let (out, report) = wp261_run(
        "wp268-fr1-a01",
        &[("m.cpp", pre, post)],
        &[("m.cpp", "--target=aarch64-linux-android30")],
        "relocate legacy => :: acme",
        None,
    );
    wp268_not_parsed(&out, &report, "'acme' is unavailable: not available on Android").unwrap();
}

/// WP-268 FR1 WA-1 (`review-probes/268` `a02`): `availability(android, introduced=21,
/// obsoleted=29)` reordered onto the latest opening under `--target=aarch64-linux-android30`.
/// `clang++-19` rejects `post` (`obsoleted in Android 29`); Slip returns `verified` until KR22.
#[test]
fn wp268_fr1_a02_android_availability_obsoleted_reordered() {
    let pre = "namespace legacy __attribute__((availability(android, introduced=21, \
               obsoleted=29))) { int a() { return 1; } }\n\
               namespace legacy { int b() { return 2; } }\n\
               int u() { return legacy::b(); }\n";
    let post = "namespace acme { int a() { return 1; } }\n\
                namespace acme __attribute__((availability(android, introduced=21, \
                obsoleted=29))) { int b() { return 2; } }\n\
                int u() { return acme::b(); }\n";
    let (out, report) = wp261_run(
        "wp268-fr1-a02",
        &[("m.cpp", pre, post)],
        &[("m.cpp", "--target=aarch64-linux-android30")],
        "relocate legacy => :: acme",
        None,
    );
    wp268_not_parsed(&out, &report, "'acme' is unavailable: obsoleted in Android 29").unwrap();
}

/// WP-268 FR1 WA-1 (`review-probes/268` `a03`): `availability(android, introduced=21,
/// deprecated=24)` reordered onto the latest opening under `--target=aarch64-linux-android30
/// -Werror=deprecated-declarations`. `clang++-19` rejects `post`; Slip returns `verified`
/// until KR22.
#[test]
fn wp268_fr1_a03_android_availability_deprecated_werror_reordered() {
    let pre = "namespace legacy __attribute__((availability(android, introduced=21, \
               deprecated=24))) { int a() { return 1; } }\n\
               namespace legacy { int b() { return 2; } }\n\
               int u() { return legacy::b(); }\n";
    let post = "namespace acme { int a() { return 1; } }\n\
                namespace acme __attribute__((availability(android, introduced=21, \
                deprecated=24))) { int b() { return 2; } }\n\
                int u() { return acme::b(); }\n";
    let (out, report) = wp261_run(
        "wp268-fr1-a03",
        &[("m.cpp", pre, post)],
        &[("m.cpp", "--target=aarch64-linux-android30 -Werror=deprecated-declarations")],
        "relocate legacy => :: acme",
        None,
    );
    wp268_not_parsed(
        &out,
        &report,
        "'acme' is deprecated: first deprecated in Android 24 [-Werror,-Wdeprecated-declarations]",
    )
    .unwrap();
}

/// WP-268 FR1 WA-1 (`review-probes/268` `a05`): `availability(android, unavailable)` added on
/// a single namespace opening under `--target=aarch64-linux-android30`. `clang++-19` rejects
/// `post`; Slip returns `verified` until KR22.
#[test]
fn wp268_fr1_a05_android_availability_unavailable_added() {
    let pre = "namespace legacy { int a() { return 1; } }\nint u() { return legacy::a(); }\n";
    let post = "namespace acme __attribute__((availability(android, unavailable))) \
                { int a() { return 1; } }\nint u() { return acme::a(); }\n";
    let (out, report) = wp261_run(
        "wp268-fr1-a05",
        &[("m.cpp", pre, post)],
        &[("m.cpp", "--target=aarch64-linux-android30")],
        "relocate legacy => :: acme",
        None,
    );
    wp268_not_parsed(&out, &report, "'acme' is unavailable: not available on Android").unwrap();
}

/// WP-268 FR1 WA-1 control (`review-probes/268` `a04`): `availability(android, introduced=21,
/// deprecated=24)` dropped under `--target=aarch64-linux-android30` without `-Werror`.
/// Diagnostics only in `clang++-19` (1 warning in `pre`, 0 in `post`; both compile with
/// identical symbols). Kiln WP-4306 records AVAILABILITY. The digest fails
/// closed until that kind is classified.
#[test]
fn wp268_fr1_a04_android_availability_deprecated_dropped_control() {
    let pre = "namespace legacy { int a() { return 1; } }\n\
               namespace legacy __attribute__((availability(android, introduced=21, \
               deprecated=24))) { int b() { return 2; } }\n\
               int u() { return legacy::a(); }\n";
    let post = "namespace acme { int a() { return 1; } }\n\
                namespace acme { int b() { return 2; } }\n\
                int u() { return acme::a(); }\n";
    let (out, report) = wp261_run(
        "wp268-fr1-a04",
        &[("m.cpp", pre, post)],
        &[("m.cpp", "--target=aarch64-linux-android30")],
        "relocate legacy => :: acme",
        None,
    );
    wp291_unaccounted_attr(&out, &report, "legacy");
}

/// WP-268 FR1 N-2 (`review-probes/268` `n01`): `[[deprecated("m")]]` moved from a member
/// (`a()`) to the namespace opening under `-Werror=deprecated-declarations`. Both `clang++-19`
/// and Kiln reject `post`, so verify fails closed as `not_parsed`.
#[test]
fn wp268_fr1_n01_deprecated_member_to_opening_werror_not_parsed() {
    let pre = "namespace legacy { [[deprecated(\"m\")]] int a() { return 1; } \
               int b() { return 2; } }\nint u() { return legacy::b(); }\n";
    let post = "namespace [[deprecated(\"m\")]] acme { int a() { return 1; } \
                int b() { return 2; } }\nint u() { return acme::b(); }\n";
    let (out, report) = wp261_run(
        "wp268-fr1-n01",
        &[("m.cpp", pre, post)],
        &[("m.cpp", "-Werror=deprecated-declarations")],
        "relocate legacy => :: acme",
        None,
    );
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 0, 1, 0, 0, 0], "{out:?}");
    assert!(out.stderr.contains("slip: not_parsed: "), "{out:?}");
}

/// WP-268 FR1 N-2 (`review-probes/268` `n03`): GNU `__attribute__((deprecated("old")))`
/// reordered from the first opening to the latest opening before the use under
/// `-Werror=deprecated-declarations`. Fails closed as `not_parsed`.
#[test]
fn wp268_fr1_n03_gnu_deprecated_reordered_werror_not_parsed() {
    let pre = "namespace legacy __attribute__((deprecated(\"old\"))) { int a() { return 1; } }\n\
               namespace legacy { int b() { return 2; } }\n\
               int u() { return legacy::b(); }\n";
    let post = "namespace acme { int a() { return 1; } }\n\
                namespace acme __attribute__((deprecated(\"old\"))) { int b() { return 2; } }\n\
                int u() { return acme::b(); }\n";
    let (out, report) = wp261_run(
        "wp268-fr1-n03",
        &[("m.cpp", pre, post)],
        &[("m.cpp", "-Werror=deprecated-declarations")],
        "relocate legacy => :: acme",
        None,
    );
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 0, 1, 0, 0, 0], "{out:?}");
    assert!(out.stderr.contains("slip: not_parsed: "), "{out:?}");
}

/// WP-268 FR1 M7 (`review-probes/268` `m7a`): `visibility("hidden")` implies
/// `type_visibility("hidden")` when `type_visibility` is not written separately (`clang++-19`:
/// identical `HIDDEN` symbols for `S::~S()`, vtable, and typeinfo on both sides). Must verify;
/// killed by mutant M7 (dropping `.or(own)` from `ty` in `crates/slip_digest/src/enclosing.rs`).
#[test]
fn wp268_fr1_m7a_visibility_implies_type_visibility() {
    let pre = "namespace legacy __attribute__((visibility(\"hidden\"), \
               type_visibility(\"hidden\"))) { struct S { virtual ~S(); }; S::~S() {} }\n";
    let post = "namespace acme __attribute__((visibility(\"hidden\"))) \
                { struct S { virtual ~S(); }; S::~S() {} }\n";
    wp261_verifies("wp268-fr1-m7a", pre, post, None);
}

/// WP-268 FR1 conservative rejection (`review-probes/268` `v01`): declaration in a hidden
/// opening, definition in a plain opening (`clang++-19` produces identical symbols on both
/// sides). Known conservative limit (`VisibilityByUse` -> `indeterminate` on `legacy::f()`),
/// not a wrong answer; pinned so any future change that makes it verify shows up.
#[test]
fn wp268_fr1_v01_decl_hidden_def_plain_conservative_indeterminate() {
    let pre = "namespace legacy __attribute__((visibility(\"hidden\"))) { int f(); }\n\
               namespace legacy { int f() { return 1; } }\n\
               int u() { return legacy::f(); }\n";
    let post = "namespace acme __attribute__((visibility(\"hidden\"))) { int f(); }\n\
                namespace acme { int f() { return 1; } }\n\
                int u() { return acme::f(); }\n";
    let (out, report) = wp261_one("wp268-fr1-v01", pre, post, None);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(
        groups(&report),
        [("indeterminate".to_owned(), "legacy::f()".to_owned())],
        "{out:?}"
    );
}

/// WP-268 FR1 conservative rejection (`review-probes/268` `v01x`): declaration in a hidden
/// opening, plain reopening, then qualified out-of-line definition (`clang++-19` produces
/// identical symbols on both sides). Known conservative limit (`VisibilityByUse` ->
/// `indeterminate` on `legacy::f()`), not a wrong answer; pinned so any future change shows up.
#[test]
fn wp268_fr1_v01x_def_qualified_outside_conservative_indeterminate() {
    let pre = "namespace legacy __attribute__((visibility(\"hidden\"))) { int f(); }\n\
               namespace legacy { }\nint legacy::f() { return 1; }\n";
    let post = "namespace acme __attribute__((visibility(\"hidden\"))) { int f(); }\n\
                namespace acme { }\nint acme::f() { return 1; }\n";
    let (out, report) = wp261_one("wp268-fr1-v01x", pre, post, None);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(
        groups(&report),
        [("indeterminate".to_owned(), "legacy::f()".to_owned())],
        "{out:?}"
    );
}

/// WP-268 FR1 conservative rejection (`review-probes/268` `v04x`): namespace opening drops
/// `visibility("hidden")` while `struct S` carries explicit `visibility("default")`
/// (`clang++-19` produces identical `DEFAULT` symbols on both sides). Known conservative limit
/// (`changed legacy::S`, because row `enclosing` records the enclosing opening's visibility
/// separately from the class's own attribute), not a wrong answer; pinned so any future change
/// shows up.
#[test]
fn wp268_fr1_v04x_ns_attr_dropped_class_default_conservative_changed() {
    let pre = "namespace legacy __attribute__((visibility(\"hidden\"))) { struct \
               __attribute__((visibility(\"default\"))) S { virtual ~S(); int m(); }; \
               S::~S() {} int S::m() { return 1; } }\n";
    let post = "namespace acme { struct __attribute__((visibility(\"default\"))) S \
                { virtual ~S(); int m(); }; S::~S() {} int S::m() { return 1; } }\n";
    let (out, report) = wp261_one("wp268-fr1-v04x", pre, post, None);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(groups(&report), [("changed".to_owned(), "legacy::S".to_owned())], "{out:?}");
}

/// WP-268 FR1 conservative rejection (`review-probes/268` `n02`): `[[deprecated("a")]]` vs
/// `[[deprecated("b")]]` on the first opening (before a plain reopening; `clang++-19` produces
/// identical symbols and 0 warnings on both sides). Known conservative limit (`changed legacy`,
/// because the availability set includes the message string), not a wrong answer; pinned so any
/// future change shows up.
#[test]
fn wp268_fr1_n02_deprecated_message_changed_conservative_changed() {
    let pre = "namespace [[deprecated(\"a\")]] legacy { int a() { return 1; } }\n\
               namespace legacy { int b() { return 2; } }\n\
               int u() { return legacy::b(); }\n";
    let post = "namespace [[deprecated(\"b\")]] acme { int a() { return 1; } }\n\
                namespace acme { int b() { return 2; } }\n\
                int u() { return acme::b(); }\n";
    let (out, report) = wp261_one("wp268-fr1-n02", pre, post, None);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(groups(&report), [("changed".to_owned(), "legacy".to_owned())], "{out:?}");
}

/// WP-268 FR1 sweep (`sw04`): C++11 `[[clang::availability(android, unavailable)]]` spelling
/// reordered onto the latest opening under `--target=aarch64-linux-android30`. `clang++-19`
/// rejects `post` (exit 1); Kiln drops `[[clang::availability(...)]]` under `attr_triage.rs:142`
/// (`G | CL`), so Slip returns `verified` until KR22.
#[test]
fn wp268_fr1_sw04_android_cxx11_clang_availability_unavailable() {
    let pre = "namespace [[clang::availability(android, unavailable)]] legacy \
               { int a() { return 1; } }\n\
               namespace legacy { int b() { return 2; } }\n\
               int u() { return legacy::b(); }\n";
    let post = "namespace acme { int a() { return 1; } }\n\
                namespace [[clang::availability(android, unavailable)]] acme \
                { int b() { return 2; } }\n\
                int u() { return acme::b(); }\n";
    let (out, report) = wp261_run(
        "wp268-fr1-sw04",
        &[("m.cpp", pre, post)],
        &[("m.cpp", "--target=aarch64-linux-android30")],
        "relocate legacy => :: acme",
        None,
    );
    wp268_not_parsed(&out, &report, "'acme' is unavailable: not available on Android").unwrap();
}

/// WP-268 FR1 sweep (KR23): `__attribute__((error("boom")))` added on a namespace opening.
/// `clang++-19 -fsyntax-only` rejects `post` with a hard error (`error: 'error' attribute only
/// applies to functions`, exit 1); Kiln triages `error` as Class C (`attr_triage.rs:183`) and
/// drops it without subject checking, so Slip returns `verified` today.
#[test]
fn wp268_fr1_kr23_error_attr_on_namespace() {
    let pre = "namespace legacy { int a() { return 1; } }\nint u() { return legacy::a(); }\n";
    let post = "namespace acme __attribute__((error(\"boom\"))) { int a() { return 1; } }\n\
                int u() { return acme::a(); }\n";
    let (out, report) = wp261_one("wp268-fr1-kr23-error-ns", pre, post, None);
    wp268_not_parsed(&out, &report, "'error' attribute only applies to functions").unwrap();
}

/// WP-268 FR1 sweep (KR23): `__attribute__((warning("warn")))` added on a namespace opening.
/// `clang++-19 -fsyntax-only` rejects `post` with a hard error (`error: 'warning' attribute
/// only applies to functions`, exit 1); Kiln triages `warning` as Class C (`attr_triage.rs:332`)
/// and drops it silently, so Slip returns `verified` today.
#[test]
fn wp268_fr1_kr23_warning_attr_on_namespace() {
    let pre = "namespace legacy { int a() { return 1; } }\nint u() { return legacy::a(); }\n";
    let post = "namespace acme __attribute__((warning(\"warn\"))) { int a() { return 1; } }\n\
                int u() { return acme::a(); }\n";
    let (out, report) = wp261_one("wp268-fr1-kr23-warning-ns", pre, post, None);
    wp268_not_parsed(&out, &report, "'warning' attribute only applies to functions").unwrap();
}

/// WP-268 FR1 sweep (KR23): `__attribute__((objc_ownership(strong)))` added on a namespace
/// opening. `clang++-19 -fsyntax-only` rejects `post` with a hard error (`error: 'objc_ownership'
/// attribute only applies to variables`, exit 1); Kiln triages `objc_ownership` as Class C
/// (`attr_triage.rs:251`) and drops it silently, so Slip returns `verified` today.
#[test]
fn wp268_fr1_kr23_objc_ownership_on_namespace() {
    let pre = "namespace legacy { int a() { return 1; } }\nint u() { return legacy::a(); }\n";
    let post = "namespace acme __attribute__((objc_ownership(strong))) \
                { int a() { return 1; } }\nint u() { return acme::a(); }\n";
    let (out, report) = wp261_one("wp268-fr1-kr23-objc-ownership-ns", pre, post, None);
    wp268_not_parsed(&out, &report, "'objc_ownership' attribute only applies to variables")
        .unwrap();
}

/// WP-268 FR1 sweep (KR23): `__attribute__((type_tag_for_datatype(mpi, int)))` added on a
/// namespace opening. `clang++-19 -fsyntax-only` rejects `post` with a hard error (`error:
/// 'type_tag_for_datatype' attribute only applies to variables`, exit 1); Kiln triages it as
/// Class C (`attr_triage.rs:325`) and drops it silently, so Slip returns `verified` today.
#[test]
fn wp268_fr1_kr23_type_tag_for_datatype_on_namespace() {
    let pre = "namespace legacy { int a() { return 1; } }\nint u() { return legacy::a(); }\n";
    let post = "namespace acme __attribute__((type_tag_for_datatype(mpi, int))) \
                { int a() { return 1; } }\nint u() { return acme::a(); }\n";
    let (out, report) = wp261_one("wp268-fr1-kr23-type-tag-ns", pre, post, None);
    wp268_not_parsed(&out, &report, "'type_tag_for_datatype' attribute only applies to variables")
        .unwrap();
}

/// WP-268 FR1 sweep (KR23): `__attribute__((opencl_unroll_hint(2)))` added on a namespace
/// opening. `clang++-19 -fsyntax-only` rejects `post` with a hard error (`error:
/// 'opencl_unroll_hint' attribute cannot be applied to a declaration`, exit 1); Kiln triages it
/// as Class C (`attr_triage.rs:261`) and drops it silently, so Slip returns `verified` today.
#[test]
fn wp268_fr1_kr23_opencl_unroll_hint_on_namespace() {
    let pre = "namespace legacy { int a() { return 1; } }\nint u() { return legacy::a(); }\n";
    let post = "namespace acme __attribute__((opencl_unroll_hint(2))) \
                { int a() { return 1; } }\nint u() { return acme::a(); }\n";
    let (out, report) = wp261_one("wp268-fr1-kr23-opencl-unroll-ns", pre, post, None);
    wp268_not_parsed(
        &out,
        &report,
        "'opencl_unroll_hint' attribute cannot be applied to a declaration",
    )
    .unwrap();
}

/// WP-268 FR1 sweep (KR23): `__attribute__((error("boom")))` added on a called function inside
/// a namespace. `clang++-19 -fsyntax-only` accepts `post` (exit 0), while `clang++-19 -c`
/// (codegen) rejects `post` with a hard error (`error: call to 'acme::a()' declared with 'error'
/// attribute: boom`, exit 1). Slip verifies at the current pin. Kiln WP-4308 exposes
/// ERROR and Slip reports indeterminate until the kind is classified. This pin expects
/// the classified finding `changed legacy::a()`.
#[test]
#[ignore = "KR23: Kiln WP-4308"]
fn wp268_fr1_kr23_error_attr_on_called_function() {
    let pre = "namespace legacy { int a(); }\nint u() { return legacy::a(); }\n";
    let post = "namespace acme { __attribute__((error(\"boom\"))) int a(); }\n\
                int u() { return acme::a(); }\n";
    let (out, report) = wp261_one("wp268-fr1-kr23-error-fn", pre, post, None);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(groups(&report), [("changed".to_owned(), "legacy::a()".to_owned())], "{out:?}");
}

const WP268_AVAILABILITY_PRE: &str =
    "namespace legacy { int a() { return 1; } }\nint u() { return legacy::a(); }\n";

fn wp268_android(name: &str, pre: &str, post: &str) -> (Out, Value) {
    wp261_run(
        name,
        &[("m.cpp", pre, post)],
        &[("m.cpp", "--target=aarch64-linux-android30")],
        "relocate legacy => :: acme",
        None,
    )
}

#[test]
fn wp268_fr2_m01_android_unavailable_function() {
    let post = "namespace acme { int a() __attribute__((availability(android, unavailable))); \
                int a() { return 1; } }\nint u() { return acme::a(); }\n";
    let (out, report) = wp268_android("wp268-fr2-m01", WP268_AVAILABILITY_PRE, post);
    wp268_not_parsed(&out, &report, "'a' is unavailable: not available on Android").unwrap();
}

#[test]
fn wp268_fr2_m02_android_strict_future_function() {
    let post = "namespace acme { int a() __attribute__((availability(android, strict, introduced=31))); \
                int a() { return 1; } }\nint u() { return acme::a(); }\n";
    let (out, report) = wp268_android("wp268-fr2-m02", WP268_AVAILABILITY_PRE, post);
    wp268_not_parsed(&out, &report, "'a' is unavailable: introduced in Android 31 android")
        .unwrap();
}

// WP-4306 adds the availability kind. At that pin this control fails closed
// until Slip classifies the kind. Clang accepts both images.
#[test]
fn wp268_fr2_m03_android_nonstrict_future_is_unaccounted() {
    let post = "namespace acme { int a() __attribute__((availability(android, introduced=31))); \
                int a() { return 1; } }\nint u() { return acme::a(); }\n";
    let (out, report) = wp268_android("wp268-fr2-m03", WP268_AVAILABILITY_PRE, post);
    wp291_unaccounted_attr(&out, &report, "legacy::a()");
}

#[test]
fn wp268_fr2_m04_android_obsoleted_function_with_replacement() {
    let post = "namespace acme { int a() __attribute__((availability(android, introduced=21, \
                obsoleted=29, replacement=\"b\"))); int a() { return 1; } }\n\
                int u() { return acme::a(); }\n";
    let (out, report) = wp268_android("wp268-fr2-m04", WP268_AVAILABILITY_PRE, post);
    wp268_not_parsed(&out, &report, "'a' is unavailable: obsoleted in Android 29").unwrap();
}

#[test]
fn wp268_fr2_m05_unavailable_function_fails_closed() {
    let post = "namespace acme { int a() __attribute__((unavailable(\"x\"))); \
                int a() { return 1; } }\nint u() { return acme::a(); }\n";
    let (out, report) = wp261_one("wp268-fr2-m05", WP268_AVAILABILITY_PRE, post, None);
    wp268_not_parsed(&out, &report, "'a' is unavailable: x").unwrap();
    assert!(wp268_not_parsed(&out, &report, "'S' is unavailable: x").is_err());
}

#[test]
fn wp268_fr2_m06_android_strict_future_namespace() {
    let post = "namespace acme __attribute__((availability(android, strict, introduced=31))) \
                { int a() { return 1; } }\nint u() { return acme::a(); }\n";
    let (out, report) = wp268_android("wp268-fr2-m06", WP268_AVAILABILITY_PRE, post);
    wp268_not_parsed(&out, &report, "'acme' is unavailable: introduced in Android 31 android")
        .unwrap();
}

#[test]
fn wp268_fr2_m08_android_namespace_availability_via_pragma() {
    let post = "#pragma clang attribute push(__attribute__((availability(android, unavailable))), apply_to = namespace)\n\
                namespace acme { int a() { return 1; } }\n\
                #pragma clang attribute pop\n\
                int u() { return acme::a(); }\n";
    let (out, report) = wp268_android("wp268-fr2-m08", WP268_AVAILABILITY_PRE, post);
    wp268_not_parsed(&out, &report, "'acme' is unavailable: not available on Android").unwrap();
}

// WP-4306 exposes this availability kind on Android and the unclassified
// kind makes this control fail closed. Clang ignores the iOS platform here.
#[test]
fn wp268_fr2_m24_android_ignores_ios_availability() {
    let post = "namespace acme { int a() __attribute__((availability(ios, unavailable))); \
                int a() { return 1; } }\nint u() { return acme::a(); }\n";
    let (out, report) = wp268_android("wp268-fr2-m24", WP268_AVAILABILITY_PRE, post);
    wp291_unaccounted_attr(&out, &report, "legacy::a()");
}

#[test]
fn wp268_fr2_m25_android_unavailable_class() {
    let pre = "namespace legacy { struct S { int x; }; }\n\
               int u() { legacy::S s{1}; return s.x; }\n";
    let post = "namespace acme { struct __attribute__((availability(android, unavailable))) S \
                { int x; }; }\nint u() { acme::S s{1}; return s.x; }\n";
    let (out, report) = wp268_android("wp268-fr2-m25", pre, post);
    wp268_not_parsed(&out, &report, "'S' is unavailable: not available on Android").unwrap();
}

#[test]
fn wp268_fr2_m26_gnu_error_on_namespace() {
    let post = "namespace [[gnu::error(\"boom\")]] acme { int a() { return 1; } }\n\
                int u() { return acme::a(); }\n";
    let (out, report) = wp261_one("wp268-fr2-m26", WP268_AVAILABILITY_PRE, post, None);
    wp268_not_parsed(&out, &report, "'gnu::error' attribute only applies to functions").unwrap();
}

// WP-4308 exposes ERROR on both images, leading to not_verified until
// Slip classifies the kind. Clang accepts both uncalled declarations.
#[test]
fn wp268_fr2_kr23_uncalled_error_function_is_unaccounted() {
    let pre = "namespace legacy { __attribute__((error(\"boom\"))) int a(); }\n\
               int u() { return 1; }\n";
    let post = "namespace acme { __attribute__((error(\"boom\"))) int a(); }\n\
                int u() { return 1; }\n";
    let (out, report) = wp261_one("wp268-fr2-kr23-uncalled-fn", pre, post, None);
    wp291_unaccounted_attr(&out, &report, "legacy::a()");
}

// The C++11 GNU spelling of the control above (review 268r3 `c06`). It also
// flips to not_verified at the pin move until Slip classifies ERROR.
#[test]
fn wp268_fr4_c06_uncalled_cxx11_gnu_error_function_is_unaccounted() {
    let pre = "namespace legacy { [[gnu::error(\"boom\")]] int a(); }\nint u() { return 1; }\n";
    let post = "namespace acme { [[gnu::error(\"boom\")]] int a(); }\nint u() { return 1; }\n";
    let (out, report) = wp261_one("wp268-fr4-c06-uncalled-cxx11-fn", pre, post, None);
    wp291_unaccounted_attr(&out, &report, "legacy::a()");
}

// Each row runs its own parse, declare and verify so one diagnostic cannot
// hide another. The namespace sources stay identical across both Kiln WPs.
macro_rules! wp268_namespace_subjects {
    ($(($attribute:literal, $diagnostic:literal)),+ $(,)?) => {
        [$(
            ($attribute, concat!(
                "namespace acme __attribute__((", $attribute, ")) { int a() { return 1; } }\n",
                "int u() { return acme::a(); }\n",
            ), $diagnostic)
        ),+]
    };
}

fn wp268_subject_matrix(cases: &[(&str, &str, &str)]) {
    let failures: Vec<_> = cases
        .iter()
        .enumerate()
        .filter_map(|(index, (attribute, post, diagnostic))| {
            let name = format!("wp268-fr3-subject-{index}");
            let (out, report) = wp261_run(
                &name,
                &[("m.cpp", WP268_AVAILABILITY_PRE, post)],
                &[("m.cpp", "--target=x86_64-unknown-linux-gnu")],
                "relocate legacy => :: acme",
                None,
            );
            wp268_not_parsed(&out, &report, diagnostic)
                .err()
                .map(|message| format!("{attribute}: {message}"))
        })
        .collect();
    assert!(failures.is_empty(), "{} attribute cases:\n{}", failures.len(), failures.join("\n"));
}

// These rows emit the exact post-image diagnostics at `1ff41c089`.
const WP4307_NAMESPACE_SUBJECTS: &[(&str, &str, &str)] = &wp268_namespace_subjects![
    (
        "amdgpu_flat_work_group_size(1,64)",
        "'amdgpu_flat_work_group_size' attribute only applies to kernel functions"
    ),
    (
        "amdgpu_max_num_work_groups(1)",
        "'amdgpu_max_num_work_groups' attribute only applies to kernel functions"
    ),
    ("amdgpu_num_sgpr(1)", "'amdgpu_num_sgpr' attribute only applies to kernel functions"),
    ("amdgpu_num_vgpr(1)", "'amdgpu_num_vgpr' attribute only applies to kernel functions"),
    ("amdgpu_waves_per_eu(1)", "'amdgpu_waves_per_eu' attribute only applies to kernel functions"),
    (
        "argument_with_type_tag(mpi,1,2)",
        "'argument_with_type_tag' attribute only applies to non-K&R-style functions"
    ),
    (
        "available_only_in_default_eval_method",
        "'available_only_in_default_eval_method' attribute only applies to typedefs"
    ),
    (
        "capability(\"x\")",
        "'capability' attribute only applies to structs, unions, classes, and typedefs"
    ),
    (
        "carries_dependency",
        "'carries_dependency' attribute only applies to parameters, Objective-C methods, and functions"
    ),
    ("cf_audited_transfer", "'cf_audited_transfer' attribute only applies to functions"),
    ("cf_unknown_transfer", "'cf_unknown_transfer' attribute only applies to functions"),
    ("error(\"x\")", "'error' attribute only applies to functions"),
    (
        "intel_reqd_sub_group_size(8)",
        "'intel_reqd_sub_group_size' attribute only applies to functions"
    ),
    ("ns_error_domain(X)", "'ns_error_domain' attribute only applies to enums"),
    (
        "objc_arc_weak_reference_unavailable",
        "'objc_arc_weak_reference_unavailable' attribute only applies to Objective-C interfaces"
    ),
    ("objc_boxable", "'objc_boxable' attribute only applies to structs, unions, and classes"),
    (
        "objc_bridge(X)",
        "'objc_bridge' attribute only applies to structs, unions, classes, and typedefs"
    ),
    (
        "objc_bridge_mutable(X)",
        "'objc_bridge_mutable' attribute only applies to structs, unions, and classes"
    ),
    ("objc_class_stub", "'objc_class_stub' attribute only applies to Objective-C interfaces"),
    (
        "objc_designated_initializer",
        "'objc_designated_initializer' attribute only applies to Objective-C methods"
    ),
    ("objc_exception", "'objc_exception' attribute only applies to Objective-C interfaces"),
    ("objc_method_family", "'objc_method_family' attribute only applies to Objective-C methods"),
    ("objc_ownership(strong)", "'objc_ownership' attribute only applies to variables"),
    ("objc_precise_lifetime", "'objc_precise_lifetime' attribute only applies to variables"),
    (
        "objc_protocol_requires_explicit_implementation",
        "'objc_protocol_requires_explicit_implementation' attribute only applies to Objective-C protocols"
    ),
    (
        "objc_requires_property_definitions",
        "'objc_requires_property_definitions' attribute only applies to Objective-C interfaces"
    ),
    ("objc_requires_super", "'objc_requires_super' attribute only applies to Objective-C methods"),
    (
        "objc_returns_inner_pointer",
        "'objc_returns_inner_pointer' attribute only applies to Objective-C methods and Objective-C properties"
    ),
    ("objc_root_class", "'objc_root_class' attribute only applies to Objective-C interfaces"),
    (
        "objc_runtime_name",
        "'objc_runtime_name' attribute only applies to Objective-C interfaces and Objective-C protocols"
    ),
    (
        "objc_runtime_visible",
        "'objc_runtime_visible' attribute only applies to Objective-C interfaces"
    ),
    (
        "objc_subclassing_restricted",
        "'objc_subclassing_restricted' attribute only applies to Objective-C interfaces"
    ),
    ("opencl_unroll_hint", "'opencl_unroll_hint' attribute cannot be applied to a declaration"),
    (
        "pointer_with_type_tag(mpi,1,2)",
        "'pointer_with_type_tag' attribute only applies to non-K&R-style functions"
    ),
    ("preferred_type", "'preferred_type' attribute only applies to bit-field data members"),
    ("reqd_work_group_size(1,1,1)", "'reqd_work_group_size' attribute only applies to functions"),
    (
        "shared_capability(\"x\")",
        "'shared_capability' attribute only applies to structs, unions, classes, and typedefs"
    ),
    (
        "swift_async_name(\"f()\")",
        "'swift_async_name' attribute only applies to Objective-C methods and functions"
    ),
    (
        "swift_bridge(\"x\")",
        "'swift_bridge' attribute only applies to tag types, typedefs, Objective-C interfaces, and Objective-C protocols"
    ),
    ("swift_bridged_typedef", "'swift_bridged_typedef' attribute only applies to typedefs"),
    ("swift_error", "'swift_error' attribute only applies to functions and Objective-C methods"),
    ("swift_newtype", "'swift_newtype' attribute only applies to typedefs"),
    ("swift_objc_members", "'swift_objc_members' attribute only applies to Objective-C interfaces"),
    ("swift_wrapper", "'swift_wrapper' attribute only applies to typedefs"),
    (
        "type_tag_for_datatype(mpi, int)",
        "'type_tag_for_datatype' attribute only applies to variables"
    ),
    ("vec_type_hint", "'vec_type_hint' attribute only applies to functions"),
    ("vecreturn", "'vecreturn' attribute only applies to classes"),
    ("warning(\"x\")", "'warning' attribute only applies to functions"),
    ("work_group_size_hint(1,1,1)", "'work_group_size_hint' attribute only applies to functions"),
];

#[test]
fn wp268_fr3_wp4307_attribute_subject_matrix() {
    let on_function = (
        "vecreturn on a function",
        "namespace acme { __attribute__((vecreturn)) int a() { return 1; } }\n\
         int u() { return acme::a(); }\n",
        "'vecreturn' attribute only applies to classes",
    );
    wp268_subject_matrix(&[WP4307_NAMESPACE_SUBJECTS, &[on_function]].concat());
}

// These three rows still verify at `1ff41c089`, and Kiln main `889e6a2a0`
// still accepts them.
// The strings pin Kiln's -fclang-compat=22 text for the pending Kiln subject
// and argument checks. The two `try_acquire*` rows moved to
// `wp268_attributes::compat_level_subjects` (WP-268 FR4 MF-3).
#[test]
#[ignore = "Kiln WP-4370 (KR24)"]
fn wp268_fr3_wp4370_attribute_subject_matrix() {
    wp268_subject_matrix(&wp268_namespace_subjects![
        ("external_source_symbol", "'external_source_symbol' attribute takes at least 1 argument"),
        (
            "objc_bridge_related",
            "'objc_bridge_related' attribute only applies to structs, unions, and classes"
        ),
        (
            "reinitializes",
            "'reinitializes' attribute only applies to non-static non-const member functions"
        ),
    ]);
}

#[test]
fn wp268_fr2_kr24_vecreturn_on_class_verifies() {
    let pre = "namespace legacy { struct __attribute__((vecreturn)) S { \
               int x __attribute__((vector_size(16))); }; }\n";
    let post = "namespace acme { struct __attribute__((vecreturn)) S { \
                int x __attribute__((vector_size(16))); }; }\n";
    let (out, report) = wp261_run(
        "wp268-fr2-kr24-valid-class",
        &[("m.cpp", pre, post)],
        &[("m.cpp", "--target=x86_64-unknown-linux-gnu")],
        "relocate legacy => :: acme",
        None,
    );
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0]);
}

// ----- WP-279 (WP-270 SF-1): `dependent_libraries` end to end --------------------

const WP279_PRE: &str = "#include \"d.h\"\nnamespace legacy { int mine(); }\n\
                         using namespace legacy;\nint u() { return mine() + abs2(1); }\n";
const WP279_POST: &str = "#include \"d.h\"\nnamespace acme { int mine(); }\n\
                          using namespace legacy;\nusing namespace acme;\n\
                          int u() { return mine() + abs2(1); }\n";
const WP279_DEP: &str = "namespace legacy { int abs2(int); }\n";
const WP279_LIB: &str = "#pragma comment(lib, \"m\")\n";

/// Every `dependent_libraries` pragma case must end `not_verified` (status 1),
/// observer state `mismatch`, with an `indeterminate <order>` group and
/// `dependent_libraries` named on stdout.
fn wp279_indeterminate_order(out: &Out, report: &Value) {
    assert_verdict(out, report, "not_verified");
    assert_eq!(states(report), [0, 0, 1, 0, 0, 0, 0], "{out:?}");
    let g = groups(report);
    assert!(g.iter().any(|(k, n)| k == "indeterminate" && n == "<order>"), "{g:?} {out:?}");
    assert!(out.stdout.contains("dependent_libraries"), "{out:?}");
    // WP-279 (the cause census): the declared indeterminate finding names
    // the walk's cause.
    let order = get(report, "findings.groups")
        .as_array()
        .unwrap()
        .iter()
        .find(|g| str_at(g, "kind") == "indeterminate" && str_at(g, "name") == "<order>")
        .unwrap();
    assert_eq!(str_at(order, "cause"), "unsupported Ast/dependent_libraries", "{out:?}");
}

/// WP-279 SF-1 control: no `#pragma comment(lib, ...)` in either tree verifies.
#[test]
fn wp279_dependent_libraries_control_no_pragma_verifies() {
    wp261_verifies("wp279-ctl", WP279_PRE, WP279_POST, Some(WP279_DEP));
}

/// WP-279 SF-1: same `#pragma comment(lib, "m")` on both sides is `not_verified`.
#[test]
fn wp279_dependent_libraries_same_pragma_owned_not_verified() {
    let (out, report) = wp261_one(
        "wp279-same",
        &format!("{WP279_LIB}{WP279_PRE}"),
        &format!("{WP279_LIB}{WP279_POST}"),
        Some(WP279_DEP),
    );
    wp279_indeterminate_order(&out, &report);
}

/// WP-279 SF-1: `#pragma comment(lib, "m")` dropped by the post-image is `not_verified`.
#[test]
fn wp279_dependent_libraries_pragma_dropped_not_verified() {
    let (out, report) =
        wp261_one("wp279-drop", &format!("{WP279_LIB}{WP279_PRE}"), WP279_POST, Some(WP279_DEP));
    wp279_indeterminate_order(&out, &report);
}

/// WP-279 SF-1: `#pragma comment(lib, "m")` added by the post-image is `not_verified`.
#[test]
fn wp279_dependent_libraries_pragma_added_not_verified() {
    let (out, report) =
        wp261_one("wp279-add", WP279_PRE, &format!("{WP279_LIB}{WP279_POST}"), Some(WP279_DEP));
    wp279_indeterminate_order(&out, &report);
}

/// WP-279 SF-1: `#pragma comment(lib, "m")` only in the read-only header is `not_verified`.
#[test]
fn wp279_dependent_libraries_pragma_in_readonly_header_not_verified() {
    let (out, report) =
        wp261_one("wp279-ro", WP279_PRE, WP279_POST, Some(&format!("{WP279_LIB}{WP279_DEP}")));
    wp279_indeterminate_order(&out, &report);
}

/// WP-279 SF-1: library name changed through a macro (`"m"` -> `"pthread"`) is `not_verified`.
#[test]
fn wp279_dependent_libraries_pragma_renamed_by_macro_not_verified() {
    let pre = format!("#define L \"m\"\n#pragma comment(lib, L)\n{WP279_PRE}");
    let post = format!("#define L \"pthread\"\n#pragma comment(lib, L)\n{WP279_POST}");
    let (out, report) = wp261_one("wp279-mac", &pre, &post, Some(WP279_DEP));
    wp279_indeterminate_order(&out, &report);
}

/// WP-297 design stop 4. Qualifying the lookup through `v` keeps the
/// inline flag as the only difference beyond the declared relocation.
#[test]
fn verify_rejects_inline_flip() {
    let image = |root, written_inline| {
        format!(
            "namespace {root} {{ {written_inline}namespace v {{ int f() {{ return 1; }} }} }}\n\
             int u() {{ return {root}::v::f(); }}\n"
        )
    };
    for (label, pre_inline, flipped_inline) in
        [("remove-inline", "inline ", ""), ("add-inline", "", "inline ")]
    {
        let pre = image("legacy", pre_inline);
        let correct = image("acme", pre_inline);
        wp261_verifies(&format!("wp297-{label}-control"), &pre, &correct, None);

        let flipped = image("acme", flipped_inline);
        let (out, report) = wp261_one(&format!("wp297-{label}"), &pre, &flipped, None);
        assert_verdict(&out, &report, "not_verified");
        assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0], "{out:?}");
        assert_eq!(u64_at(&report, "findings.total"), 1, "{out:?}");
        assert_eq!(groups(&report), [("changed".to_owned(), "legacy::v".to_owned())], "{out:?}");
    }
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

// A second worker can request entirely different groups and locations.
// Neither the compare nor the finding trace can be taken from the cache.
#[test]
fn wp483_new_detail_and_interrupted_snapshot() {
    use slip_exec::pool::{self, JobExtra, Options, WorkerCommand};
    use slip_exec::worker::{ImageIdentity, Post};
    use slip_exec::{admission::Config, jobserver::Pool, process::ProcSampler};
    let f = two_units("wp483-replay");
    let plan = f.parse();
    let store = Store::open(&f.path("store"), Access::Exclusive).unwrap();
    let declared = store.publish_declared(&Declared::none().to_bytes()).unwrap();
    let roots = PostImage::Tree(vec![(
        f.path("s").into_os_string().into_encoded_bytes(),
        f.path("post").into_os_string().into_encoded_bytes(),
    )]);
    let extra =
        JobExtra { post: Some(Post { pre: 0, declared, image: roots }), ..JobExtra::default() };
    let exe = std::fs::File::open(SLIP).unwrap();
    let meta = exe.metadata().unwrap();
    let digest = slip_model::hash::content_digest(&std::fs::read(SLIP).unwrap());
    let image = ImageIdentity { dev: meta.dev(), ino: meta.ino(), digest };
    let worker = WorkerCommand {
        program: SLIP.into(),
        args: ["__worker", "--worker-jobs", "1", "--worker-stack", "67108864"]
            .map(Into::into)
            .to_vec(),
        env_remove: vec![],
    };
    let observers = f.plan(&plan).observers;
    let o = observers[0].id;
    let send = |hint, hit| {
        let mut options = Options::new(1, Config::with_budget(0));
        options.image_identity = hint;
        let summary = pool::run_with(
            &store,
            &Digest::from_hex(&plan).unwrap(),
            &observers[..1],
            slip_model::Phase::Verify,
            0,
            &extra,
            &worker,
            &options,
            &Pool::none().with_jobs(1),
            &ProcSampler,
        )
        .unwrap();
        let job = summary.run.jobs.last().unwrap();
        let work = job.verify.unwrap();
        assert_eq!(work.pre_cached, hit, "{summary:?}");
        assert_eq!(work.frontend_runs, if hit { 1 } else { 2 });
        let (shard, id) = f.shard(&plan, "verify", 0, &o);
        assert_eq!(counter(&shard, "verify.reparsed"), Some(1));
        assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        assert_eq!(job.shard, Some(id));
        shard
    };
    f.write("post/u0.cpp", &U0.replace("h(1)", "h('1')"));
    let dir = store.enable_verify_pre().unwrap();
    let unhinted = send(None, false);
    let wrong = ImageIdentity { ino: image.ino.wrapping_add(1), ..image };
    assert_eq!(unhinted.to_bytes(), send(Some(wrong), false).to_bytes());
    let wrong_dev = ImageIdentity { dev: image.dev.wrapping_add(1), ..image };
    assert_eq!(unhinted.to_bytes(), send(Some(wrong_dev), false).to_bytes());
    assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
    let run = |hit| send(Some(image), hit);
    let first = run(false);
    assert_eq!(unhinted.to_bytes(), first.to_bytes());
    if !cfg!(target_os = "linux") {
        assert_eq!(first.to_bytes(), run(false).to_bytes());
        return;
    }
    assert_eq!(first.to_bytes(), run(true).to_bytes());
    assert_eq!(first.to_bytes(), send(None, false).to_bytes());
    assert_eq!(first.to_bytes(), send(Some(wrong), false).to_bytes());
    f.write("post/u0.cpp", U0);
    f.write("post/a.h", &HEADER.replace("int g(", "long g("));
    let second = run(true);
    assert_ne!(first.verdict, second.verdict);
    assert!(second.verdict.as_ref().unwrap().findings.iter().any(|f| f.location.is_some()));
    let path = std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
    let bytes = std::fs::read(&path).unwrap();
    std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
    assert_eq!(second.to_bytes(), run(false).to_bytes());
    let mut broken = std::fs::read(&path).unwrap();
    broken[0] ^= 1;
    std::fs::write(&path, broken).unwrap();
    assert_eq!(second.to_bytes(), run(false).to_bytes());
    assert_eq!(second.to_bytes(), run(true).to_bytes());
}

/// A stuck opening cannot contain the explicit specialisation of a moved
/// primary. Exercise the judge with this broken image independently of S7.
#[test]
fn wp466_specialisation_in_the_wrong_namespace_is_refuted() {
    let pre = "namespace legacy { template<class T> struct Box {}; }\n\
               namespace legacy { template<> struct Box<int> {}; }\n";
    let bad = pre.replacen("namespace legacy", "namespace acme", 1);
    let (out, report) = wp261_one("wp466-separated", pre, &bad, None);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 0, 1, 0, 0, 0], "{out:?}");
    wp261_verifies("wp466-together", pre, &pre.replace("legacy", "acme"), None);
}
