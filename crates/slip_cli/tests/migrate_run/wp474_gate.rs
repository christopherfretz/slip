//! WP-474. A gate repair (a pin or a
//! reader freeze) must not make a later, otherwise publishable image
//! unpublishable.
use super::*;

/// The read-only part of `legacy` that stays.
const DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\n\
    namespace yaml { int stays_yaml(); }\n\
    namespace sys {\nint stays_sys();\nnamespace fs { int stays_fs(); }\n}\n}\n";
const OWN_YAML: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\n\
    namespace yaml {\n#define OWN_YAML 1\nint stays_yaml();\n\n}\n}\n";
const CLEAR: &str = "#include \"own.h\"\nusing namespace legacy;\n#include \"uses.h\"\n\
    namespace legacy { int owned_fn() { return 1; } }\n\
    int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n";
// An attempt that makes a closure commits no key, so the row of
// `missing` that it cannot write is missed (WP-350). R2
// can waive it unless this reader also used a relaxed pair. Moving
// the function changes its stringized name, providing that pair until
// the rollback restores the call. Neither condition alone blocks R2.
const DISCARDED: &str = "struct Agg { using X = Agg; };\n\
    template<class T, int N = [] { return 1; }()> auto miss(int) -> typename T::missing;\n\
    template<class T> long miss(...);\n\
    int m = sizeof(miss<Agg>(0));\n";
/// `DISCARDED` until WP-802. The row that its match missed, that of the `->`,
/// is written now: shown by builds to come between Kiln `3c6aabacdc` and
/// `7692dd3a57`, and WP-5603 there by reading.
const ARROW: &str = "template<class...> using void_t = void;\n\
    template<class T> T &&dv();\n\
    struct Agg { using X = Agg; };\n\
    template<class T, class = void> struct P { static constexpr int v = 0; };\n\
    template<class T> struct P<T, void_t<decltype(dv<T *>()->~X())>> { static constexpr int v = 1; };\n\
    static_assert(P<int>::v == 0);\n";

fn logged(name: &str) -> String {
    format!(
        "void log_call(const char *, int);\n\
        #define TRACE(expr) log_call(#expr, expr)\n\
        inline void logged() {{ TRACE(legacy::{name}()); }}\n"
    )
}

fn nominated() -> String {
    format!("{CLEAR}{DISCARDED}{}", logged("owned_fn"))
}

#[path = "wp492_pending.rs"]
mod wp492_pending;

const B: &str =
    "namespace yaml { int b_yaml(); }\n#include \"uses.h\"\nint user2() { return b_yaml(); }\n";
/// A mover whose out-of-line member is defined in a read-only header: the
/// first gate rejects `u.cpp` (it does not parse) and freezes it.
const H: &str = "#pragma once\nnamespace legacy { template <class T> struct V { int get(); \
    int k() { return 2; } }; }\n#include \"dep/impl.h\"\n";
const IMPL: &str =
    "#pragma once\nnamespace legacy { template <class T> int V<T>::get() { return 1; } }\n";
const U: &str = "#include \"h.h\"\nint f() { legacy::V<int> v; return v.get() + v.k(); }\n";

fn run(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (String, Value) {
    run_in(&test_root(tag), files, tus)
}

fn run_in(root: &Path, files: &[(&str, &str)], tus: &[&str]) -> (String, Value) {
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), tus);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.clone()),
        ("--owned", src.clone()),
        ("--readonly", dep.clone()),
        ("--store", root.join("store")),
        ("--patch", root.join("final.patch")),
        ("--vfs", root.join("vfs.json")),
        ("--declared", root.join("declared.decl")),
        ("--summary", root.join("summary.json")),
        ("--relative-to", src.clone()),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    (patch, summary)
}

fn nomination_only(summary: &Value) {
    let gate = get_field(rounds_of(summary).last().unwrap(), "publication").unwrap();
    assert!(get_u64(gate, "nomination_only").unwrap() > 0, "{gate:?}");
    assert!(get_u64(gate, "unverified").unwrap() > 0, "{gate:?}");
}

/// Whether the first gate that checked `a.cpp` found a row of it missed.
fn a_row_is_missed(root: &Path, summary: &Value) -> bool {
    use slip_model::Shard;

    let plan = Digest::from_hex(get_str(summary, "plan").unwrap()).unwrap();
    let observer = Digest::from_hex(get_str(unit(summary, "/a.cpp"), "observer").unwrap()).unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let gate = rounds_of(summary).iter().find_map(|r| get_field(r, "publication")).unwrap();
    let round = get_u64(gate, "verify_round").unwrap();
    let bytes = store.read_shard(&plan, Phase::Verify, round, &observer).unwrap().unwrap();
    let findings = Shard::from_bytes(&bytes).unwrap().verdict.unwrap().findings;
    findings.iter().filter_map(|f| f.location.as_ref()).any(|at| {
        [&at.pre, &at.post].iter().any(|site| site.what == "unaccounted kiln/spec-row-miss")
    })
}

const MOVED: &str = "+namespace acme { int owned_fn() { return 1; }";

/// The original contest without the skipped dependency now passes the
/// outcome tier after one retry. Check the exact written directive too.
#[test]
fn wp492_clear_contest_after_one_retry() {
    let (patch, report, summary) = wp343_run_edited(
        "wp492-clear-contest",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("uses.h", "using namespace yaml;\n"),
            ("a.cpp", CLEAR),
            ("b.cpp", B),
        ],
        &["a.cpp", "b.cpp"],
        false,
    );
    assert!(patch.contains(MOVED), "{patch}");
    let rounds = rounds_of(&summary);
    assert_eq!(rounds.len(), 2);
    assert_eq!(get_str(&rounds[0], "stop_reason"), Some("continue"));
    assert_eq!(get_str(&rounds[1], "stop_reason"), Some("refusal_free"));
    let gate = rounds[1].get("publication").unwrap();
    assert_eq!(get_u64(gate, "nomination_only"), Some(0));
    assert_eq!(get_u64(gate, "unverified"), Some(0));
    let rows = report.get("verified_by_outcome").unwrap().as_array().unwrap();
    assert_eq!(rows.len(), 1);
    let sites = rows[0].get("nominations").unwrap().as_array().unwrap();
    assert_eq!(sites.len(), 1);
    assert!(get_str(&sites[0], "file").unwrap().ends_with("a.cpp"));
    assert_eq!(get_u64(&sites[0], "line"), Some(2));
    assert_eq!(get_u64(&sites[0], "witnesses"), Some(0));
}

/// The contest with a discarded match publishes its move with the
/// dropped nomination reported (the gate publishes it unverified).
#[test]
fn wp474_nomination_only_publishes_without_a_prior_repair() {
    let root = test_root("wp474-gate-control");
    let (patch, summary) = run_in(
        &root,
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("uses.h", "using namespace yaml;\n"),
            ("a.cpp", &nominated()),
            ("b.cpp", B),
        ],
        &["a.cpp", "b.cpp"],
    );
    nomination_only(&summary);
    assert!(a_row_is_missed(&root, &summary));
    assert!(get_str(&summary, "overlay").is_some(), "{summary:?}");
    assert!(patch.contains(MOVED), "{patch}");
}

/// The same fixture plus an unrelated reader the first gate freezes.
/// After that repair the final image still holds a nomination-only
/// (unverified) reader, which an ordinary image may publish.
#[test]
fn wp474_gate_freeze_then_nomination_only_still_publishes() {
    let root = test_root("wp474-gate-attack");
    let (patch, summary) = run_in(
        &root,
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("uses.h", "using namespace yaml;\n"),
            ("a.cpp", &nominated()),
            ("b.cpp", B),
            ("h.h", H),
            ("dep/impl.h", IMPL),
            ("u.cpp", U),
        ],
        &["a.cpp", "b.cpp", "u.cpp"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let first = rounds_of(&summary).iter().find_map(|r| get_field(r, "publication")).unwrap();
    assert_eq!(get_u64(first, "frozen_added"), Some(1), "{first:?}");
    nomination_only(&summary);
    assert!(a_row_is_missed(&root, &summary));
    assert!(get_str(&summary, "overlay").is_some(), "{summary:?}");
    assert!(patch.contains(MOVED), "{patch}");
}

/// The macro refusal withdraws q.cpp first. If enabled, the judge can
/// certify a dependent call but cannot release the unverified image.
#[test]
fn wp474_unverified_judged_choice_cannot_finish_a_rollback() {
    nominated_after_rollback("wp474-judge-after-rollback", "4");
}

#[test]
fn wp474_ordinary_gate_withdraws_the_unverified_reader_after_rollback() {
    nominated_after_rollback("wp474-ordinary-after-rollback", "0");
}

/// Links `a.cpp` in `dir` with what it calls, and returns what `user` gives with
/// clang 19 and with each of GCC 13 and 14 that the host has.
fn values(dir: &Path, standard: &str) -> Vec<Option<i32>> {
    let main = "namespace legacy { int dep_anchor() { return 2; } \
                namespace yaml { int stays_yaml() { return 4; } } }\n\
                void log_call(const char *, int) {}\nint user();\nint main() { return user(); }\n";
    fs::write(dir.join("value.cpp"), main).unwrap();
    let gcc = wp630_known_base::both_gcc();
    let compilers =
        std::iter::once(oracle::oracle().link()).chain(gcc.iter().map(oracle::Subject::command));
    let value = |mut compiler: std::process::Command| {
        compiler.env("PATH", std::env::var_os("PATH").unwrap());
        compiler.arg(format!("-std={standard}")).arg("-w");
        compiler.args([dir.join("a.cpp"), dir.join("value.cpp")]);
        let output = compiler.arg("-o").arg(dir.join("value")).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        proc::program(dir.join("value")).status().unwrap().code()
    };
    compilers.map(value).collect()
}

/// The gate has nothing against the reader whose row is written: it is
/// published and keeps its value.
#[test]
fn wp802_a_reader_whose_arrow_has_its_row_is_published_after_a_rollback() {
    for (standard, judge) in ["c++20", "c++23"].iter().flat_map(|s| [(*s, "4"), (*s, "0")]) {
        let root = test_root(&format!("wp802-arrow-{standard}-{judge}"));
        let reader = format!("{CLEAR}{ARROW}{}", logged("owned_fn"));
        let files = strict_files(&reader, (DEP, "using namespace yaml;\n"), Q);
        let summary = wp438_judge::run_with_standard(
            &root,
            judge,
            wp438_judge::SOURCE,
            "stay legacy::s()\n",
            &files,
            &["--max-rounds", "20"],
            standard,
        );
        only_q_frozen(&summary);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        let changed: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
        assert_eq!(changed, ["a.cpp", "m.cpp", "own.h"]);

        let (src, patched) = (root.join("src"), root.join("patched"));
        fs::create_dir_all(patched.join("dep")).unwrap();
        for (path, text) in &files {
            fs::write(patched.join(path), text).unwrap();
        }
        let vfs = json::parse(&fs::read(root.join("vfs.json")).unwrap()).unwrap();
        for dir in wp463_ladders::rows(&vfs, "roots") {
            for file in wp463_ladders::rows(dir, "contents") {
                let blob = get_str(file, "external-contents").unwrap();
                fs::copy(blob, patched.join(get_str(file, "name").unwrap())).unwrap();
            }
        }
        let image = fs::read_to_string(patched.join("a.cpp")).unwrap();
        assert!(image.contains("TRACE(acme::owned_fn())"), "{image}");
        for dir in [&src, &patched] {
            let values = values(dir, standard);
            assert!(values.iter().all(|v| *v == Some(7)), "{standard}: {values:?}");
        }
    }
}

const Q: &str = "#include \"h.h\"\n#define CALL_S s()\nnamespace legacy {\n\
                       inline int m() { return 1; }\n}\ninline int u() { return m() + CALL_S; }\n";

fn strict_run(
    root: &Path,
    reader: &str,
    judge: &str,
    main: &str,
    (dep, uses): (&str, &str),
    q: &str,
    options: &[&str],
) -> Value {
    wp438_judge::run_with_options(
        root,
        judge,
        main,
        "stay legacy::s()\n",
        &strict_files(reader, (dep, uses), q),
        options,
    )
}

fn strict_files<'a>(
    reader: &'a str,
    (dep, uses): (&'a str, &'a str),
    q: &'a str,
) -> [(&'static str, &'a str); 8] {
    [
        ("dep/keep.h", dep),
        ("own.h", OWN_YAML),
        ("uses.h", uses),
        ("a.cpp", reader),
        ("dep/observe.h", wp492_pending::SKIPPED),
        ("b.cpp", B),
        ("h.h", "#pragma once\ninline namespace legacy {\ninline int s() { return 0; }\n}\n"),
        ("q.cpp", q),
    ]
}

fn nominated_after_rollback(tag: &str, judge: &str) {
    let root = test_root(tag);
    let summary = strict_run(
        &root,
        &nominated(),
        judge,
        wp438_judge::SOURCE,
        (DEP, "using namespace yaml;\n"),
        Q,
        &["--max-rounds", "20"],
    );
    check_withdrawal(&summary, judge);
    assert!(a_row_is_missed(&root, &summary));
    published_remainder(&root, &summary, "+namespace acme::detail");
}

fn check_withdrawal(summary: &Value, judge: &str) {
    let rounds = rounds_of(summary);
    let withdrawal = rounds.iter().position(|r| get_u64(r, "frozen_added") == Some(1)).unwrap();
    let gate = rounds[withdrawal + 1..].iter().find_map(|r| get_field(r, "publication")).unwrap();
    if judge != "0" {
        let judged = rounds[withdrawal + 1..]
            .iter()
            .find(|r| get_u64(r, "m4.rq.judge.passes") == Some(1))
            .unwrap();
        let pass = &judged.get("judge_passes").unwrap().as_array().unwrap()[0];
        assert_eq!(get_field(pass, "preview"), Some(&Value::Bool(false)));
        assert_eq!(get_u64(pass, "m4.rq.cert.post"), Some(1));
        assert_eq!(get_u64(judged, "m4.rq.cert.post"), Some(0));
        assert!(get_u64(gate, "verify_round").unwrap() > get_u64(pass, "verify_round").unwrap());
    }
    assert_eq!(get_u64(gate, "unverified"), Some(1));
    assert_eq!(get_u64(gate, "nomination_only"), Some(1));
    assert_eq!(get_u64(gate, "frozen_added"), Some(1));
    let frozen = summary.get("frozen_observers").unwrap().as_array().unwrap();
    assert_eq!(frozen.len(), 2);
    assert!(frozen.iter().any(|r| get_str(r, "cause") == Some("nomination_only")
        && get_str(r, "main_path").unwrap().ends_with("/a.cpp")));
    let checked = get_field(rounds.last().unwrap(), "publication").unwrap();
    assert!(get_u64(checked, "verify_round").unwrap() > get_u64(gate, "verify_round").unwrap());
    assert_eq!(get_field(checked, "checked"), Some(&Value::Bool(true)));
    for key in ["nomination_only", "frozen_added"] {
        assert_eq!(get_u64(checked, key), Some(0));
    }
    for key in ["rejected", "no_pre_image"] {
        assert!(checked.get(key).unwrap().as_array().unwrap().is_empty());
    }
}

fn published_remainder(root: &Path, summary: &Value, expected: &str) {
    use slip_model::Shard;

    let gates: Vec<_> = rounds_of(summary).iter().filter_map(|r| r.get("publication")).collect();
    let (last, prior) = gates.split_last().unwrap();
    assert_eq!(get_u64(last, "unverified"), Some(0));
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_str(summary, "plan_state"), Some("partial"));
    assert!(get_str(summary, "overlay").is_some());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains(expected), "{patch}");
    assert!(!patch.contains("uses.h"), "{patch}");
    let changed: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
    assert_eq!(changed, ["m.cpp"]);

    // Check the same reader on each side of the rollback. Its discarded
    // match remains, but the changed string and R2 refusal disappear.
    let plan = Digest::from_hex(get_str(summary, "plan").unwrap()).unwrap();
    let observer = Digest::from_hex(get_str(unit(summary, "/a.cpp"), "observer").unwrap()).unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let read = |gate: &Value| {
        let round = get_u64(gate, "verify_round").unwrap();
        let bytes = store.read_shard(&plan, Phase::Verify, round, &observer).unwrap().unwrap();
        Shard::from_bytes(&bytes).unwrap()
    };
    let count = |shard: &Shard, key: &str| {
        shard.counters.iter().find(|c| c.name == key).map_or(0, |c| c.value)
    };
    assert!(!prior.is_empty());
    for gate in prior {
        let before = read(gate);
        assert_eq!(count(&before, "verify.findings.nominations_clear"), 2);
        assert_eq!(count(&before, "verify.relaxed.strings"), 1);
        assert_eq!(count(&before, "verify.outcome.refused.r2"), 1);
        assert!(before.by_outcome.is_none());
    }
    let after = read(last);
    assert_eq!(count(&after, "verify.relaxed.strings"), 0);
    assert_eq!(count(&after, "verify.outcome.refused.r2"), 0);
    assert!(after.by_outcome.unwrap().waived.iter().any(|row| {
        row.kind == "operands" && row.cause == "kiln/spec-row-miss" && row.keys == 1
    }));
}

// q.cpp's fixed-point withdrawal requires a fully verified remainder.
// After the gate withholds a.cpp for the dropped nomination, b.cpp still
// moves shared() in uses.h. This keeps a.cpp unverified for one more gate.
fn shared_retry(root: &Path, options: &[&str]) -> Value {
    let uses = format!(
        "#ifndef OMIT\nusing namespace yaml;\n\
        namespace legacy {{ inline int shared() {{ return 1; }} }}\n{}#endif\n",
        logged("shared")
    );
    let summary = strict_run(
        root,
        &format!("{CLEAR}{DISCARDED}"),
        "0",
        "namespace legacy { int spare(); }\n",
        (DEP, &uses),
        &format!("{Q}#define OMIT\n#include \"uses.h\"\n"),
        options,
    );
    check_shared_retry(&summary);
    assert!(a_row_is_missed(root, &summary));
    summary
}

fn check_shared_retry(summary: &Value) {
    let rounds = rounds_of(summary);
    let frozen = summary.get("frozen_observers").unwrap().as_array().unwrap();
    assert_eq!(frozen.len(), 2);
    for (file, cause, round) in [("/q.cpp", "inline_view", 3), ("/a.cpp", "nomination_only", 4)] {
        let reader =
            frozen.iter().find(|r| get_str(r, "main_path").unwrap().ends_with(file)).unwrap();
        assert_eq!(get_str(reader, "cause"), Some(cause));
        assert_eq!(get_u64(reader, "first_failed_round"), Some(round));
    }
    // q.cpp reads uses.h with the declaration skipped. Its shared-file
    // retry must wait while the gate can still withdraw a new reader.
    assert_eq!(get_u64(&rounds[3], "pins_added"), Some(0));
    for (index, added) in [(3, 1), (4, 0)] {
        let gate = rounds[index].get("publication").unwrap();
        assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
        assert!(gate.get("rejected").unwrap().as_array().unwrap().is_empty());
        assert_eq!(get_u64(gate, "unverified"), Some(1));
        assert_eq!(get_u64(gate, "nomination_only"), Some(1));
        assert_eq!(get_u64(gate, "frozen_added"), Some(added));
        assert_eq!(get_u64(gate, "pins_added"), Some(0));
    }
}

#[test]
fn wp474_held_nomination_retries_the_shared_writer_and_publishes() {
    let root = test_root("wp474-held-nomination");
    let summary = shared_retry(&root, &["--max-rounds", "4", "--max-pins", "2"]);
    check_shared_pin(&summary);
    let pins = summary.get("stayer_census").unwrap().get("pinned_by_class").unwrap();
    assert_eq!(get_u64(pins, "shared_with_held_reader"), Some(1));
    published_remainder(&root, &summary, "+namespace acme { int spare(); }");
}

fn check_shared_pin(summary: &Value) {
    let rounds = rounds_of(summary);
    // No new gate repair is available. The retry itself must pin the
    // writer, then a fresh verification must check the held reader.
    let retry = &rounds[4];
    assert_eq!(get_str(retry, "stop_reason"), Some("continue"));
    assert_eq!(get_u64(retry, "pins_added"), Some(1));
    assert_eq!(get_u64(retry, "frozen_added"), Some(0));
    assert_eq!(rounds.len(), 6);
    let checked = rounds[5].get("publication").unwrap();
    let prior = retry.get("publication").unwrap();
    assert!(get_u64(checked, "verify_round").unwrap() > get_u64(prior, "verify_round").unwrap());
    assert_eq!(checked.get("checked"), Some(&Value::Bool(true)));
    for key in ["rejected", "no_pre_image"] {
        assert!(checked.get(key).unwrap().as_array().unwrap().is_empty());
    }
}

/// A gate withdrawal can leave an otherwise accepted write in a shared
/// input. The residue budget only controls site refusals. It must not
/// prevent the driver from pinning this writer and verifying the remainder.
#[test]
fn wp474_shared_writer_still_retries_with_a_residue_budget() {
    for options in [&[][..], &["--residue-budget", "1"]] {
        let root = test_root("wp474-budget-shared");
        let summary = wp438_judge::run_with_options(
            &root,
            "0",
            "#include \"shared.h\"\nnamespace legacy { int spare(); }\n",
            "",
            &[
                ("h.h", H),
                ("dep/impl.h", IMPL),
                ("shared.h", "namespace legacy { int shared(); }\n"),
                ("u.cpp", &format!("{U}#include \"shared.h\"\n")),
            ],
            options,
        );
        let rounds = rounds_of(&summary);
        let first = rounds[0].get("publication").unwrap();
        assert_eq!(get_u64(first, "frozen_added"), Some(1));
        let held = summary.get("frozen_observers").unwrap().as_array().unwrap();
        assert_eq!(held.len(), 1);
        assert!(get_str(&held[0], "main_path").unwrap().ends_with("/u.cpp"));
        assert_eq!(get_str(&held[0], "cause"), Some("verify_rejected"));

        // The second gate itself passes and takes no pins. The shared
        // writer alone forces a third verification.
        let retry = &rounds[1];
        let gate = retry.get("publication").unwrap();
        assert!(gate.get("rejected").unwrap().as_array().unwrap().is_empty());
        assert_eq!(get_u64(gate, "pins_added"), Some(0));
        assert_eq!(get_u64(retry, "pins_added"), Some(1), "{options:?}");
        let pins = summary.get("stayer_census").unwrap().get("pinned_by_class").unwrap();
        assert_eq!(get_u64(pins, "shared_with_held_reader"), Some(1));
        assert_eq!(rounds.len(), 3);
        let final_gate = rounds[2].get("publication").unwrap();
        assert!(
            get_u64(final_gate, "verify_round").unwrap() > get_u64(gate, "verify_round").unwrap()
        );
        assert_eq!(final_gate.get("checked"), Some(&Value::Bool(true)));
        assert_eq!(get_u64(final_gate, "unverified"), Some(0));
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        assert!(get_str(&summary, "overlay").is_some());
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains("+namespace acme { int spare(); }"), "{patch}");
        let changed: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
        assert_eq!(changed, ["m.cpp"]);
    }
}

#[test]
fn wp474_shared_retry_cannot_publish_past_the_pin_or_round_limit() {
    // One fewer pin or one fewer ordinary round than the publishing twin.
    for (limit, value, stop) in
        [("--max-pins", "1", "max_pins"), ("--max-rounds", "3", "max_rounds")]
    {
        let root = test_root(&format!("wp474-held-{stop}"));
        let summary = shared_retry(&root, &[limit, value]);
        assert_eq!(get_str(&summary, "stop_reason"), Some(stop));
        assert_eq!(rounds_of(&summary).len(), 5);
        assert_eq!(get_u64(&rounds_of(&summary)[4], "pins_added"), Some(0));
        assert_eq!(summary.get("overlay"), Some(&Value::Null));
        assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
    }
}

/// A plan-wide header-unit guard is still in force after its readers
/// freeze. The independent insertion must stay too. A replacement in a
/// different reader can still publish.
#[test]
fn wp474_nine_guard_readers_and_the_insertion_writer_stay() {
    let root = test_root("wp474-g1");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let guards: Vec<_> = (0..9).map(|i| format!("guard{i}.cppm")).collect();
    let mut tus = vec!["unit.cpp", "b.cpp"];
    for name in &guards {
        fs::write(src.join(name), "extern int untouched;\n").unwrap();
        tus.push(name);
    }
    fs::write(src.join("unit.cpp"), "namespace legacy {\nint a(){ return 1; }\nint s(){return 1;}\n}\nusing namespace legacy;\nint f(){return a()+s();}\n").unwrap();
    fs::write(src.join("b.cpp"), "namespace legacy { int spare(){return 9;} }\n").unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &tus);
    let db = fs::read_to_string(&cdb)
        .unwrap()
        .replace("\"-std=c++20\"", "\"-x\", \"c++\", \"-std=c++20\"");
    fs::write(&cdb, db).unwrap();
    fs::write(root.join("policy"), "stay legacy::s()\n").unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src),
        ("--policy", root.join("policy")),
        ("--store", root.join("store")),
        ("--patch", root.join("final.patch")),
        ("--summary", root.join("summary.json")),
        ("--vfs", root.join("vfs.json")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let rounds = rounds_of(&summary);
    let reasons = get_field(&rounds[0], "pin_none_by_reason").unwrap();
    assert_eq!(get_u64(reasons, "header_units"), Some(1));
    assert_eq!(get_u64(&rounds[0], "frozen_added"), Some(10));
    let frozen = summary.get("frozen_observers").unwrap().as_array().unwrap();
    assert!(frozen.iter().all(|row| get_str(row, "cause") == Some("header_units")));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_str(&summary, "plan_state"), Some("partial"));
    let gate = rounds.last().unwrap().get("publication").unwrap();
    assert_eq!(get_u64(gate, "unverified"), Some(0));
    assert!(gate.get("rejected").unwrap().as_array().unwrap().is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int spare()"), "{patch}");
    assert!(!patch.contains("unit.cpp") && !patch.contains(".cppm"), "{patch}");
}

/// The using-declaration can be unkeyed, so also exercise the gate limit
/// with a rejection that definitely names a live writer. The directive through
/// the alias is a trial pin. Its target still splits after the pin, so the
/// gate releases the trial when it has to withhold the reader anyway. The
/// alias alone was the rejected change here until it was accepted
/// (`alias_targets.rs`), so the directive was added.
#[test]
fn wp474_keyed_alias_obeys_the_gate_pin_limit() {
    for limit in ["0", "1"] {
        let root = test_root(&format!("wp474-alias-{limit}"));
        let summary = wp438_judge::run_with_options(
            &root,
            "0",
            "#include \"lookup.h\"\n#include \"dep/visibility.h\"\n\
             int route::f() { return 7; }\nint caller() { return route::f() - 7 + stays(); }\n",
            "stay legacy::vfs::f\nstay legacy::stays\n",
            &[
                (
                    "lookup.h",
                    "#pragma once\nnamespace legacy {\nint stays();\nnamespace vfs {\n\
                    int moving();\nint f();\n}\nnamespace route = vfs;\n\
                    namespace app { using namespace route; }\n}\n",
                ),
                ("dep/visibility.h", "using namespace legacy;\n"),
            ],
            &["--max-pins", limit],
        );
        let rounds = rounds_of(&summary);
        let first = rounds[0].get("publication").unwrap();
        assert_eq!(first.get("rejected").unwrap().as_array().unwrap().len(), 1);
        assert_eq!(get_u64(first, "frozen_added"), Some(0));
        assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
        if limit == "0" {
            assert_eq!(get_u64(first, "pins_added"), Some(0));
            assert_eq!(rounds.len(), 1);
            assert_eq!(get_str(&summary, "stop_reason"), Some("max_pins"));
            assert_eq!(summary.get("overlay"), Some(&Value::Null));
        } else {
            assert_eq!(get_u64(first, "pins_added"), Some(1));
            assert_eq!(rounds.len(), 3);
            let second = rounds[1].get("publication").unwrap();
            assert_eq!(get_u64(second, "frozen_added"), Some(1));
            assert_eq!(second.get("pins_withdrawn").unwrap().as_array().unwrap().len(), 1);
            assert_eq!(get_u64(&rounds[1], "pins_total"), Some(0));
            assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
            assert_eq!(get_str(&summary, "plan_state"), Some("partial"));
            assert!(get_str(&summary, "overlay").is_some());
        }
    }
}

// Original WP-474 inputs, without the pending ownership record.
#[test]
fn wp492_clear_after_first_freeze() {
    let (patch, summary) = run(
        "wp492-clear-freeze",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("uses.h", "using namespace yaml;\n"),
            ("a.cpp", CLEAR),
            ("b.cpp", B),
            ("h.h", H),
            ("dep/impl.h", IMPL),
            ("u.cpp", U),
        ],
        &["a.cpp", "b.cpp", "u.cpp"],
    );
    let rounds = rounds_of(&summary);
    assert_eq!(rounds.len(), 3);
    assert_eq!(get_u64(&rounds[1], "frozen_added"), Some(1));
    clear_gate(&rounds[2]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(patch.contains(MOVED));
}

fn clear_gate(round: &Value) {
    let gate = round.get("publication").unwrap();
    assert_eq!(get_u64(gate, "nomination_only"), Some(0));
    assert_eq!(get_u64(gate, "unverified"), Some(0));
    assert_eq!(get_field(gate, "checked"), Some(&Value::Bool(true)));
    assert!(gate.get("rejected").unwrap().as_array().unwrap().is_empty());
}

fn only_q_frozen(summary: &Value) {
    let rows = summary.get("frozen_observers").unwrap().as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert!(get_str(&rows[0], "main_path").unwrap().ends_with("/q.cpp"));
    assert_eq!(get_str(&rows[0], "cause"), Some("inline_view"));
    assert_eq!(get_u64(&rows[0], "first_failed_round"), Some(3));
}

#[test]
fn wp492_clear_strict_judged_and_ordinary() {
    for judge in ["4", "0"] {
        let root = test_root(&format!("wp492-clear-strict-{judge}"));
        let summary = strict_run(
            &root,
            CLEAR,
            judge,
            wp438_judge::SOURCE,
            (DEP, "using namespace yaml;\n"),
            Q,
            &["--max-rounds", "20"],
        );
        only_q_frozen(&summary);
        let rounds = rounds_of(&summary);
        assert_eq!(rounds.len(), 4);
        if judge == "4" {
            assert_eq!(get_u64(&rounds[3], "m4.rq.judge.passes"), Some(1));
            assert_eq!(get_u64(&rounds[3], "m4.rq.cert.post"), Some(1));
        } else {
            clear_gate(&rounds[3]);
        }
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains("+namespace acme::detail"), "{patch}");
        let changed: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
        assert_eq!(changed, ["a.cpp", "m.cpp", "own.h"]);
    }
}

#[test]
fn wp492_clear_shared_retry_and_pin_limit() {
    for pins in ["2", "1"] {
        let root = test_root(&format!("wp492-clear-shared-{pins}"));
        let summary = strict_run(
            &root,
            CLEAR,
            "0",
            "namespace legacy { int spare(); }\n",
            (
                DEP,
                "#ifndef OMIT\nusing namespace yaml;\nnamespace legacy { int shared(); }\n#endif\n",
            ),
            &format!("{Q}#define OMIT\n#include \"uses.h\"\n"),
            &["--max-rounds", "4", "--max-pins", pins],
        );
        only_q_frozen(&summary);
        let rounds = rounds_of(&summary);
        clear_gate(&rounds[3]);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        if pins == "1" {
            assert_eq!(rounds.len(), 4);
            assert_eq!(get_str(&summary, "stop_reason"), Some("max_pins"));
            assert_eq!(summary.get("overlay"), Some(&Value::Null));
            assert!(patch.is_empty());
        } else {
            assert_eq!(rounds.len(), 5);
            assert_eq!(get_u64(&rounds[3], "pins_added"), Some(1));
            let by_class = summary.get("stayer_census").unwrap().get("pinned_by_class").unwrap();
            assert_eq!(get_u64(by_class, "shared_with_held_reader"), Some(1));
            clear_gate(&rounds[4]);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
            assert!(patch.contains("+namespace acme { int spare(); }"), "{patch}");
            let files: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
            assert_eq!(files, ["a.cpp", "m.cpp", "own.h"]);
        }
    }
}

#[path = "wp553_pending.rs"]
mod wp553_pending;

// After q.cpp was withdrawn the remaining readers need a fully
// verified image. The judged image also merges hook into a read-only
// declaration. That rejection must be repaired on the judged image.
fn judged_merge(root: &Path, reader: &str, nomination_only: u64) -> Value {
    let summary = strict_run(
        root,
        reader,
        "4",
        &format!("{}namespace legacy {{ int hook(int x){{return x;}} }}\n", wp438_judge::SOURCE),
        (&format!("{DEP}namespace acme {{ int hook(int); }}\n"), "using namespace yaml;\n"),
        Q,
        &["--max-rounds", "20"],
    );
    let frozen = summary.get("frozen_observers").unwrap().as_array().unwrap();
    let q = frozen.iter().find(|r| get_str(r, "main_path").unwrap().ends_with("/q.cpp")).unwrap();
    assert_eq!(get_str(q, "cause"), Some("inline_view"));
    let first = get_u64(q, "first_failed_round").unwrap();
    let judged = rounds_of(&summary)
        .iter()
        .find(|r| {
            get_u64(r, "round").unwrap() > first && get_u64(r, "m4.rq.judge.passes") == Some(1)
        })
        .unwrap();
    assert_eq!(first, 3);
    assert_eq!(get_u64(judged, "round"), Some(4));
    let pass = &judged.get("judge_passes").unwrap().as_array().unwrap()[0];
    assert_eq!(get_field(pass, "preview"), Some(&Value::Bool(false)));
    assert_eq!(get_u64(pass, "m4.rq.cert.post"), Some(1));
    let gate = judged.get("publication").expect("repair the judged image");
    assert_eq!(get_u64(gate, "verify_round").unwrap(), get_u64(pass, "verify_round").unwrap());
    assert_eq!(get_field(gate, "checked"), Some(&Value::Bool(true)));
    assert!(gate.get("rejected").unwrap().as_array().unwrap().is_empty());
    assert_eq!(get_u64(gate, "nomination_only"), Some(nomination_only));
    assert_eq!(get_u64(gate, "unverified"), Some(4));
    assert_eq!(get_u64(gate, "pins_added"), Some(1));
    let issues = summary.get("refutations").unwrap().as_array().unwrap();
    let merge = issues.iter().find(|r| get_str(r, "cause") == Some("ownership_merge")).unwrap();
    assert_eq!(get_u64(merge, "round"), get_u64(judged, "round"));
    assert_eq!(get_str(merge, "pin").unwrap(), get_str(merge, "made_key").unwrap());
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(get_str(&summary, "overlay").is_some());
    summary
}

#[path = "wp492_judged.rs"]
pub(super) mod wp492_judged;

#[test]
fn wp532_strict_rollback_repairs_the_judged_ownership_merge() {
    let root = test_root("wp532-strict");
    let summary = judged_merge(&root, CLEAR, 0);
    wp492_judged::exact_pair(&root, &summary);
    only_q_frozen(&summary);
    let rounds = rounds_of(&summary);
    assert_eq!(rounds.len(), 5);
    assert_eq!(get_str(&rounds[4], "stop_reason"), Some("refusal_free"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let changed: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
    assert_eq!(changed, ["a.cpp", "m.cpp", "own.h"]);
}

#[test]
fn wp492_strict_judged_ownership_repair_still_withholds_the_nominated_reader() {
    let root = test_root("wp492-strict-merge");
    let summary = judged_merge(&root, &nominated(), 1);
    assert!(a_row_is_missed(&root, &summary));
    let rounds = rounds_of(&summary);
    assert_eq!(rounds.len(), 7);
    let gate = rounds[5].get("publication").unwrap();
    assert_eq!(get_u64(gate, "nomination_only"), Some(1));
    assert_eq!(get_u64(gate, "frozen_added"), Some(1));
    let frozen = summary.get("frozen_observers").unwrap().as_array().unwrap();
    assert_eq!(frozen.len(), 2);
    let a = frozen.iter().find(|r| get_str(r, "main_path").unwrap().ends_with("/a.cpp")).unwrap();
    assert_eq!(get_str(a, "cause"), Some("nomination_only"));
    assert_eq!(get_u64(a, "first_failed_round"), Some(6));
    clear_gate(&rounds[6]);
    published_remainder(&root, &summary, "+namespace acme::detail");
}
