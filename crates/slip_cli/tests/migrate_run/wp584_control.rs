//! WP-584. The judged control publishes an image that one comparison
//! accepted whole, or none. It never pins.
use super::built::{gcc, with_linker};
use super::one_pass::ONE_PASS;
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::{report, rows};
use super::wp571_split::{
    LADDERS, OPEN, Run, USER, listed_first, migrate_at, migrate_limited, migrate_within, programs,
};
use super::wp584_compilers::code_at;
use super::wp584_operators::judged_image;
use super::wp636_stays::{
    Then, answered, bounded, first_answer, first_answer_of, first_search, parts, same_value, stays,
};
use super::*;

/// Each program gives the same result as C++20 and C++23, and runs as C++23.
pub(super) fn migrate(
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    options: &[&str],
    define: Option<&str>,
) -> Run {
    migrate_at("c++23", tag, main, extra, policy, options, define)
}

fn control(summary: &Value) -> &Value {
    control_at(summary, "nothing_to_propose")
}

/// The report of a run in which no unit stayed. `forward` ended the search.
fn control_at<'a>(summary: &'a Value, forward: &str) -> &'a Value {
    assert_eq!(get_u64(summary, "pins_added"), Some(0));
    assert!(stays(summary).is_empty());
    // The control plans once, whatever it finds.
    assert_eq!(rows(summary, "rounds").len(), 1);
    let c = report(summary).get("judged_control").unwrap();
    assert_eq!(get_str(c, "forward_stop"), Some(forward), "{c:?}");
    assert_eq!(get_u64(c, "reader_retries"), Some(0));
    assert!(rows(c, "outside_readers").is_empty());
    c
}

/// The state of each unit. All units of this engine are single steps.
fn steps(control: &Value) -> Vec<&str> {
    let mut states: Vec<_> = rows(control, "units")
        .iter()
        .map(|unit| {
            let [delta] = rows(unit, "deltas") else { panic!("{unit:?}") };
            assert_eq!(get_str(delta, "kind"), Some("step"));
            get_str(unit, "state").unwrap()
        })
        .collect();
    states.sort_unstable();
    states
}

/// Nothing is published. Returns the rows of the one rejected reader, by
/// its reason and whether a site is named. `stop` is the end of the run.
fn held_back<'a>(
    summary: &'a Value,
    patch: &str,
    main: &str,
    [forward, stop]: [&str; 2],
) -> Vec<(&'a str, bool)> {
    let c = control_at(summary, forward);
    assert_eq!(get_str(c, "stop"), Some(stop), "{c:?}");
    assert_eq!(get_str(summary, "stop_reason"), Some(stop));
    assert_eq!(summary.get("overlay"), Some(&Value::Null));
    assert!(patch.is_empty(), "{patch}");
    assert!(rows(summary.get("sides").unwrap(), "movers").is_empty());
    let [reader] = rows(c.get("unpublished").unwrap(), "readers") else { panic!("{c:?}") };
    assert!(get_str(reader, "main").unwrap().ends_with(main), "{reader:?}");
    assert_eq!(rows(c, "failure_readers"), std::slice::from_ref(reader.get("observer").unwrap()));
    let row = |r: &'a Value| (get_str(r, "reason").unwrap(), !rows(r, "sites").is_empty());
    rows(reader, "rows").iter().map(row).collect()
}

/// The ends of a run that has spent its judgments when the search rejects, so
/// that no unit can stay (WP-636).
const SPENT: [&str; 2] = ["budget", "budget_exhausted"];

/// The rows of the reader that the first search rejected in `m.cpp`.
fn first_rows(run: &Run) -> Vec<(&str, bool)> {
    held_back(&run.summary, &run.patch, "/m.cpp", SPENT)
}

const USE: &str = "namespace legacy { int k(){return 7;} }
namespace other { namespace acme { int k(); } }
using namespace other;
int g(){return legacy::k();}
";

/// `acme::` is ambiguous at the call, so its reader rejects one spelling
/// before the second. Two entities offer the first, which is one step
/// (WP-610).
#[test]
fn wp584_steps_reach_the_spelling_every_reader_accepts() {
    let run = migrate("wp584-steps", USE, &[("b.cpp", "int main() {}\n")], "", ONE_PASS, None);
    let c = control(&run.summary);
    assert_eq!(get_str(c, "stop"), Some("published"), "{c:?}");
    assert_eq!(run.stop(), "refusal_free");
    assert_eq!(get_u64(c, "judgments"), Some(2));
    assert_eq!(steps(c), ["accepted"]);
    assert!(c.get("unpublished").is_none());
    assert!(run.patch.contains("+int g(){return ::acme::k();}"), "{}", run.patch);
    run.sides_agree();
}

/// Here the call has three spellings, and only the last names `f`.
#[test]
fn wp584_a_step_that_did_not_help_is_withdrawn() {
    let source = "namespace legacy { namespace sys { int f() { return 7; } } }
namespace other { namespace msys { int f(); } namespace legacy { namespace msys { int f(); } } }
using namespace legacy;
using namespace other;
int q() { return sys::f(); }
int main() { return q(); }
";
    let options = [
        "--judged-control",
        "--outcome-digest",
        "only",
        "--from",
        "legacy::sys",
        "--to",
        "legacy::msys",
    ];
    for standard in ["c++17", "c++20", "c++23"] {
        let tag = format!("wp584-three-{standard}");
        let run = migrate_at(standard, &tag, source, &[], "", &options, None);
        let c = control(&run.summary);
        assert_eq!(get_str(c, "stop"), Some("published"), "{standard}: {c:?}");
        assert_eq!(get_u64(c, "judgments"), Some(3), "{standard}");
        assert_eq!(steps(c), ["accepted", "withdrawn"], "{standard}");
        let call = "+int q() { return ::legacy::msys::f(); }";
        assert!(run.patch.contains(call), "{standard}: {}", run.patch);
        assert_eq!(run.code, 7, "{standard}");
        run.sides_agree();
    }
}

/// One reader that no step can help holds back the image of all. The run that
/// goes on keeps the function which that reader's name says (WP-884).
#[test]
fn wp584_a_rejected_reader_stops_the_run_without_an_image() {
    let _back_out = one_pass::back_out_by_compiler();
    let source = "namespace acme { int f(int x){return x;} }
namespace legacy { int f(long x){return x;} }
#define FUN ::legacy::f
int main(){return FUN(0);}
namespace legacy { struct S {}; int other(S) { return 1; } }
";
    let run = |rounds, mark: &str| {
        let tag = format!("wp584-conversion-{mark}");
        migrate_within(rounds, &tag, source, &[("c.cpp", USE)], "", ONE_PASS, None)
    };
    let run = first_answer(
        "c++23",
        &Then { stop: "refusal_free", stays: &["refuted_name: legacy::f(long)"], value: 0 },
        parts,
        run,
    );
    assert_eq!(first_rows(&run), [("finding", true)]);
    assert_eq!(steps(control_at(&run.summary, "budget")), ["accepted"]);
}

/// The only candidate is the original spelling, and the reader rejects it.
/// The ladder loop pins here. The control has no step left. With the budget of
/// that search it stops, and with more what the name says stays (WP-884).
#[test]
fn wp584_no_rung_left_is_a_stop_and_not_a_pin() {
    let _back_out = one_pass::back_out_by_compiler();
    let source = "namespace legacy { int f() { return 0; } }
#define DISCARD_PASTE(...)
#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) x)
int main() { return XX(legacy::f()); }
namespace legacy { struct S {}; int other(S) { return 1; } }
";
    let run = |rounds, mark: &str| {
        migrate_within(rounds, &format!("wp584-pin-{mark}"), source, &[], "", ONE_PASS, None)
    };
    let run = first_answer(
        "c++23",
        &Then { stop: "refusal_free", stays: &["refuted_name: legacy::f()"], value: 0 },
        parts,
        run,
    );
    assert_eq!(first_rows(&run), [("diagnostic", true)]);
    let c = control_at(&run.summary, "budget");
    assert_eq!(get_u64(c, "judgments"), Some(1));
    assert!(steps(c).is_empty());
}

/// A directive without a moving subject may go back to its own spelling.
/// That parses, and the reader's next rejection is another one.
#[test]
fn wp584_the_original_spelling_is_a_step_without_a_moving_subject() {
    let _back_out = one_pass::back_out_by_compiler();
    let source = "#include \"x.h\"
using namespace legacy;
using namespace sub;
#include \"dep/other.h\"
";
    let x = "#include \"dep/d.h\"
namespace legacy { namespace sub { int f(){return 4;} } int g(){return 1;} }
";
    let extra = [
        ("x.h", x),
        ("dep/d.h", "namespace legacy { int dep(); }\n"),
        ("dep/other.h", "namespace legacy { namespace sub { int keep(); } }\n"),
    ];
    let run = |rounds: u64, mark: &str| {
        let root = test_root(&format!("wp584-follower-{mark}"));
        let rounds = rounds.to_string();
        let summary = run_with_standard(&root, &rounds, source, "", &extra, ONE_PASS, "c++23");
        (root, summary)
    };
    let (root, all) = run(40, "stays");
    let first = ["m.cpp: finding: Added", "m.cpp: finding: Removed"];
    let stays = ["finding: Removed: all that m.cpp reads: legacy::g(); legacy::sub::f()"];
    answered(&root, &all, &first, "base_verified", &stays);
    let (root, summary) = bounded(&all, |(root, summary)| (root, summary), run);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    held_back(&summary, &patch, "/m.cpp", SPENT);
    let c = control_at(&summary, "budget");
    assert_eq!(get_u64(c, "judgments"), Some(2));
    let last = rows(c, "generations").last().unwrap();
    assert_eq!(rows(&rows(last, "trials")[0], "changed").len(), 1);
}

/// One reader has both halves of the entity. Verify does not accept it, but
/// only the stale row names what is split. The reader is charged, the
/// search goes on, and `migrate` links whatever is published.
#[test]
fn wp584_a_split_entity_rejects_its_reader() {
    let _back_out = one_pass::back_out_by_compiler();
    programs(|name, main, extra, define, planned| {
        let run: Run = migrate(&format!("wp584-{name}"), main, extra, "", ONE_PASS, define);
        run.sides_agree();
        if planned {
            assert_eq!(run.stop(), "base_verified", "{name}");
            assert_eq!(get_str(control(&run.summary), "stop"), Some("published"));
            assert!(run.patch.is_empty(), "{name}: {}", run.patch);
            return;
        }
        // `f` stays, and nothing is left to write.
        assert_eq!(run.stop(), "base_verified", "{name}: {:?}", run.summary);
        assert!(run.patch.is_empty(), "{name}: {}", run.patch);
        assert_eq!(stays(&run.summary), [(vec!["legacy::f()"], "split", vec!["m.cpp"])]);
        let tag = format!("wp584-{name}-first");
        let run =
            migrate_within(first_search(&run.summary), &tag, main, extra, "", ONE_PASS, define);
        let reader = held_back(&run.summary, &run.patch, "/m.cpp", SPENT);
        assert_eq!(reader, [("split", true)], "{name}");
        let c = control_at(&run.summary, "budget");
        assert_eq!(steps(c), ["accepted"], "{name}");
        let [issue] = rows(c.get("unpublished").unwrap(), "issues") else { panic!("{c:?}") };
        assert_eq!(get_str(issue, "cause"), Some("split"));
        assert_eq!(get_str(issue, "name"), Some("legacy::f()"));
        assert_eq!(issue.get("pin"), Some(&Value::Null));
    });
}

/// The halves of `f` are in two files. Each reader agrees with its own
/// pre-image, so verify accepts both, but the program does not link. Only the
/// split verdict holds this image back. The openings of `F` and `T` have the
/// same using-directive. If `f` stays, its friend `F` stays with it, in an
/// opening that is kept with its copy of the directive, and the other copy
/// moves. The fold refuses a plan in which only one of them stays (WP-232). So
/// `f` can stay neither before the judgment (WP-726) nor after it.
#[test]
fn wp584_a_split_between_two_readers_is_not_published() {
    let _back_out = one_pass::back_out_by_compiler();
    let both = "#define BOTH(N) OPEN { } namespace N { void f() {} }\nBOTH(legacy)\n";
    let tied = "namespace ext { struct E {}; }\n\
                namespace legacy { using namespace ::ext; struct F { friend void f(); E e; }; }\n\
                namespace legacy { using namespace ::ext; struct T { E e; }; }\n";
    let main = format!("{OPEN}{both}{tied}");
    for standard in ["c++17", "c++20", "c++23"] {
        let tag = format!("wp584-two-readers-{standard}");
        let run = migrate_at(standard, &tag, &main, &[("b.cpp", USER)], "", ONE_PASS, None);
        assert_eq!(run.stop(), "rejected", "{standard}: {:?}", run.summary);
        assert!(run.patch.is_empty(), "{}", run.patch);
        let [step] = rows(report(&run.summary), "unwritten_openings") else {
            panic!("{:?}", run.summary)
        };
        assert!(get_str(step, "refused").unwrap().starts_with("fold: content_key_split: "));
        let c = report(&run.summary).get("judged_control").unwrap();
        assert!(stays(&run.summary).iter().all(|stay| stay.1 == "opening"), "{c:?}");
        // WP-820 §4: a stay that the fold refuses is no hold.
        let refused = get_field(c, "refused_stay").unwrap();
        assert!(get_str(refused, "why").unwrap().starts_with("fold: content_key_split: "));
        assert!(rows(c, "holds").is_empty(), "{c:?}");
        let why = c.get("unpublished").unwrap();
        let [reader] = rows(why, "readers") else { panic!("{c:?}") };
        assert!(get_str(reader, "main").unwrap().ends_with("/b.cpp"), "{reader:?}");
        let [row] = rows(reader, "rows") else { panic!("{reader:?}") };
        assert_eq!(get_str(row, "reason"), Some("split"));
        assert!(!rows(row, "sites").is_empty(), "{row:?}");
        // Verify accepts the reader with the stale row, and has nothing against
        // the other one.
        let [reader] = rows(c, "unverified") else { panic!("{c:?}") };
        assert!(get_str(reader, "main").unwrap().ends_with("/b.cpp"), "{reader:?}");
        assert_eq!(get_str(reader, "reasons"), Some("stale"));
        assert_eq!(reader.get("accepted"), Some(&Value::Bool(true)));
        assert!(rows(c, "stopped_by_verify_alone").is_empty(), "{c:?}");
        let [issue] = rows(why, "issues") else { panic!("{c:?}") };
        assert_eq!(get_str(issue, "cause"), Some("split"));

        // The first image the run judged, written out.
        let blame = rows(report(&run.summary), "blame");
        let image = blame[0].get("overlay").unwrap().as_str().unwrap();
        let store = Store::open(&run.root.join("store"), Access::Shared).unwrap();
        let id = Digest::from_hex(image).unwrap();
        let overlay = store.read_object(Object::Overlay, &id).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&overlay).unwrap();
        let moved = run.root.join("judged");
        fs::create_dir(&moved).unwrap();
        for file in ["b.cpp", "m.cpp"] {
            let at = overlay.find(run.root.join("src").join(file).as_os_str().as_bytes()).unwrap();
            let post = store.read_blob(&overlay.files[at].post.content).unwrap().unwrap();
            let post = String::from_utf8(post).unwrap();
            let renamed = match file {
                "b.cpp" => post == USER.replace("legacy", "acme"),
                _ => post.starts_with(&format!("{}{both}", OPEN.replace("legacy", "acme"))),
            };
            assert!(renamed, "{file}: {post}");
            fs::write(moved.join(file), post).unwrap();
        }
        let mut clang = oracle::oracle().link();
        clang.arg(format!("-std={standard}")).args(["m.cpp", "b.cpp"].map(|f| moved.join(f)));
        let out = clang.arg("-o").arg(moved.join("prog")).output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && err.contains("acme::f()"), "{err}");
    }
}

/// Without `F` the fold has a plan. `f` stays before the first judgment, and
/// the opening without a declaration is all that is written. So it is with an
/// `F` that has a friend of the global namespace too: that friend gives no tie
/// (WP-791), and `F` stays with `f`.
#[test]
fn wp726_a_function_in_two_files_stays_before_a_judgment() {
    let tied = "struct Gl {};\n\
                namespace legacy { struct F { friend Gl; friend void f(); }; }\n";
    for (name, tied) in [("two-readers", ""), ("two-readers-friend", tied)] {
        let main = format!(
            "{OPEN}#define BOTH(N) OPEN {{ }} namespace N {{ void f() {{}} }}\nBOTH(legacy)\n{tied}"
        );
        for standard in ["c++17", "c++20", "c++23"] {
            let tag = format!("wp726-{name}-{standard}");
            let extra = [("b.cpp", USER)];
            let (first, lines) =
                listed_first(standard, &tag, &main, &extra, "", ONE_PASS, &["legacy::f()"]);
            assert_eq!(stays(&first), [(vec!["legacy::f()"], "opening", vec![])]);
            wp636_stays::kept_by_the_ledger(&first, &[]);
            let census = rows(get_field(&first, "stayer_census").unwrap(), "rows");
            let row = |name| census.iter().find(|row| get_str(row, "name") == Some(name));
            let f = row("legacy::f()").unwrap();
            assert_eq!(get_str(f, "cause"), Some("hold:unwritten_opening:include_split"), "{tag}");
            assert_eq!(row("legacy::F").is_some(), !tied.is_empty(), "{tag}");
            if let Some(friend) = row("legacy::F") {
                assert_eq!(get_str(friend, "cause"), Some("hold:tie:other"), "{tag}");
                assert_eq!(get_str(friend, "follows"), get_str(f, "key"), "{tag}");
            }
            // With the line that the list proposes (WP-980).
            let run = migrate_at(standard, &tag, &main, &extra, &lines, ONE_PASS, None);
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            let written: Vec<_> =
                run.patch.lines().filter(|l| l.starts_with('+')).skip(1).collect();
            assert_eq!(written, ["+#define OPEN namespace acme"], "{tag}");
            same_value(standard, &run.root, &run.summary, 0);
        }
    }
}

/// Two directives claim one name under this rule, so one reader has no plan
/// at all. It is judged and rejected. The other readers go on to their own
/// answers, and only the missing plan holds back the image. Then all that this
/// reader reads stays, and the rest is published.
#[test]
fn wp584_a_reader_without_a_plan_is_rejected_and_the_others_go_on() {
    let _back_out = one_pass::back_out_by_compiler();
    let directives = "using namespace legacy;\nusing namespace sys;\n";
    let header = "namespace legacy { namespace sys { int f(); } }\n";
    let definition = "#include \"a.h\"
namespace legacy { namespace sys { int f() { return 7; } } }
";
    let user = "#include \"a.h\"
namespace other { namespace msys { int f(); } }
using namespace legacy;
using namespace other;
int q() { return sys::f(); }
namespace legacy { namespace sys { int moved() { return 2; } } }
";
    let extra = [("a.h", header), ("d.cpp", definition), ("n.cpp", user)];
    let options = [
        "--judged-control",
        "--outcome-digest",
        "only",
        "--from",
        "legacy::sys",
        "--to",
        "legacy::msys",
    ];
    let run = |rounds, tag: &str, main: &str| {
        let main = format!("#include \"a.h\"\n{main}int main() {{ return g(); }}\n");
        let tag = format!("wp584-unplanned-{tag}");
        migrate_within(rounds, &tag, &main, &extra, "", &options, None)
    };
    let programs = [
        ("global", "f", 55..58, format!("{directives}int g() {{ return f(); }}\n")),
        ("qualuse", "sys", 55..58, format!("{directives}int g() {{ return sys::f(); }}\n")),
        (
            "withext",
            "f",
            98..101,
            format!(
                "namespace legacy {{ int h() {{ return 0; }} }}\n{directives}\
                 int g() {{ return f() + h(); }}\n"
            ),
        ),
    ];
    let then = Then {
        stop: "refusal_free",
        stays: &["diagnostic: expected namespace name: all that m.cpp reads: legacy::sys::f()"],
        value: 7,
    };
    for (name, lost, at, main) in programs {
        let first = [
            "m.cpp: diagnostic: expected namespace name",
            &format!("m.cpp: diagnostic: use of undeclared identifier '{lost}'"),
            &format!(
                "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+{}..{} \
                 meets a claim of the plan (fail closed)",
                at.start, at.end
            ),
        ];
        let run = first_answer_of("c++23", &first, &then, parts, |rounds, mark| {
            run(rounds, &format!("{name}-{mark}"), &main)
        });
        // Neither the missing plan nor a compiler error names a site.
        let left = held_back(&run.summary, &run.patch, "/m.cpp", SPENT);
        assert_eq!(left.iter().filter(|row| **row == ("map_failed", false)).count(), 1, "{left:?}");
        assert!(left.contains(&("diagnostic", false)), "{name}: {left:?}");
        assert_eq!(steps(control_at(&run.summary, "budget")), ["accepted"], "{name}");
    }
    let Run { summary, patch, .. } = &run(20, "twin", "int g() { return legacy::sys::f(); }\n");
    assert_eq!(get_str(control(summary), "stop"), Some("published"));
    assert_eq!(steps(control(summary)), ["accepted"]);
    for line in ["int q() { return legacy::msys::f(); }", "msys { int moved() { return 2; } } }"] {
        assert!(patch.lines().any(|l| l.starts_with('+') && l.ends_with(line)), "{patch}");
    }
}

/// `g` calls an operator through a directive, in the bound of a
/// variable-length array. The digest does not support that type, so verify
/// cannot decide `g`. The result is `a.h` and `m.cpp`.
pub(super) fn bound_by_operator(hidden: &str) -> (&'static str, String) {
    let header = "enum U { u0, u1 };
namespace legacy { namespace sys {
inline int operator+(U, U) { return 7; }
inline int f() { return 1; }
} }
";
    let main = format!(
        "#include \"a.h\"
namespace legacy {{ namespace w {{ {hidden}
int g() {{ using namespace sys; return sizeof(char[u0 + u0 + 1]) == 8 ? 7 : 50; }}
}} }}
int main() {{ return legacy::w::g(); }}
"
    );
    (header, main)
}

pub(super) const SYS: [&str; 4] = ["--from", "legacy::sys", "--to", "legacy::msys"];

fn bound(rounds: u64, name: &str, hidden: &str, mode: &str) -> Run {
    let (header, main) = bound_by_operator(hidden);
    let options = [&[mode, "--records-only"], &SYS[..]].concat();
    let tag = format!("wp584-bound-{name}");
    migrate_within(rounds, &tag, &main, &[("a.h", header)], "", &options, None)
}

/// Verify's only answer is that it cannot decide. That is all it refuses alone
/// since WP-609: a row that says that something changed is the judge's finding.
fn undecided(run: &Run, name: &str, ends: [&str; 2]) {
    let left = held_back(&run.summary, &run.patch, "/m.cpp", ends);
    assert!(left.iter().all(|row| *row == ("unverified", false)), "{name}: {left:?}");
    let c = control_at(&run.summary, ends[0]);
    let [reader] = rows(c, "stopped_by_verify_alone") else { panic!("{name}: {c:?}") };
    assert_eq!(reader.get("final"), Some(&Value::Bool(true)), "{name}");
    let why = c.get("unpublished").unwrap();
    assert_eq!(why.get("publishable"), Some(&Value::Bool(false)), "{name}");
    let [unverified] = rows(c, "unverified") else { panic!("{name}: {c:?}") };
    assert_eq!(unverified.get("accepted"), Some(&Value::Bool(false)), "{name}");
    assert_eq!(unverified.get("observer"), reader.get("observer"), "{name}");
    let kinds: Vec<_> = rows(reader, "rows").iter().map(|r| get_str(r, "kind")).collect();
    assert!(kinds.contains(&Some("Indeterminate")), "{name}: {kinds:?}");
}

/// The directive's new spelling finds `w::msys`, so the operator is lost. The
/// image is WRONG with every compiler, 7 before the move and 50 after it, and
/// nothing of it is published. Verify cannot decide `g`, but what the
/// directive names has a finding of its own (WP-602). Then nothing moves, and
/// the answer that verify cannot give no longer counts (WP-623).
#[test]
fn wp584_a_changed_answer_that_verify_cannot_decide_is_not_published() {
    let _back_out = one_pass::back_out_by_compiler();
    let run = |rounds, mark: &str| {
        bound(rounds, &format!("wrong-{mark}"), "namespace msys { }", ONE_PASS[0])
    };
    let then = Then {
        stop: "base_verified",
        stays: &["finding: Removed: all that m.cpp reads: \
             legacy::sys::f(); legacy::sys::operator+(U, U)"],
        value: 7,
    };
    let run = first_answer_of("c++23", &["m.cpp: finding: Removed"], &then, parts, run);
    assert_eq!(held_back(&run.summary, &run.patch, "/m.cpp", SPENT), [("finding", false)]);
    assert_eq!(judged_values(&run, "c++23"), [Some(7), Some(50)]);
}

/// A STATED LIMIT, not wanted behaviour. Without `w::msys` the image is right,
/// but verify cannot decide `g`, and a wrong image can look the same
/// (`an_operator_rebound_beside_an_array_of_variable_bound_is_indeterminate_only`).
/// The ladder loop has the same gate, and finds nothing else to repair. No
/// edit is the cause, so all that the reader reads stays, and nothing is left to
/// publish. `--records-only`: the comparison of the compiled code decides `g`
/// (`closed_world_limits.rs`).
#[test]
fn wp584_limit_a_right_image_that_verify_cannot_decide_is_not_published() {
    let _back_out = one_pass::back_out_by_compiler();
    let run = |rounds, mark: &str| bound(rounds, &format!("right-{mark}"), "", ONE_PASS[0]);
    let stay = "unsupported TypeView/VariableArray: all that m.cpp reads: \
                legacy::sys::f(); legacy::sys::operator+(U, U)";
    let then = Then { stop: "base_verified", stays: &[stay], value: 7 };
    undecided(&first_answer("c++23", &then, parts, run), "right", SPENT);
    let ladders = bound(5, "right-ladders", "", LADDERS[0]);
    ladders.withheld("right-ladders");
    let refused = get_field(&ladders.summary, "not_accepted").unwrap();
    let [reader] = rows(refused, "readers") else { panic!("{refused:?}") };
    let reason = get_field(reader, "reason").unwrap();
    let reason = ["reason", "detail"].map(|key| get_str(reason, key));
    assert_eq!(reason, [Some("finding"), None]);
}

const UNRELATED: &str = "namespace legacy { int unrelated() { return 0; } }\n";

fn run_within(
    standard: &str,
    rounds: u64,
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
) -> Run {
    let flags = [&*format!("-std={standard}")];
    migrate_limited(&rounds.to_string(), &flags, tag, main, extra, policy, ONE_PASS)
}

/// The values of the program and of the first image the run judged, with Clang
/// and, if it is there, GCC.
fn judged_values(run: &Run, standard: &str) -> [Option<i32>; 2] {
    let image = judged_image(&run.root, &run.summary);
    let programs = [run.root.join("src/m.cpp"), image.join("m.cpp")];
    let clang =
        programs.each_ref().map(|main| code_at(standard, &run.root, oracle::oracle().link(), main));
    if let Some(gcc) = gcc("the values of a judged image") {
        let with_gcc =
            programs.each_ref().map(|main| code_at(standard, &run.root, with_linker(&gcc), main));
        assert_eq!(with_gcc, clang, "{standard}");
    }
    clang
}

/// `call` stays, and so does the class of its argument. The overload `f` moves, so the
/// `requires` no longer finds it.
fn requires(name: &str, standard: &str, otherwise: u8) -> Run {
    let main = format!(
        "{TYPE}namespace legacy {{ template <class T> int call(T x) {{
  if constexpr (requires {{ f(x); }}) return 9; else return {otherwise}; }} }}
{LATER}int main() {{ return legacy::call(legacy::A{{}}); }}
{UNRELATED}"
    );
    let run = |rounds, mark: &str| {
        let tag = format!("wp584-requires-{name}-{mark}-{standard}");
        run_within(standard, rounds, &tag, &main, &[], STAY)
    };
    let stays =
        &["finding: DerivedChanged: all of m.cpp: legacy::f(legacy::A); legacy::unrelated()"];
    first_answer(standard, &Then { stop: "base_verified", stays, value: 9 }, parts, run)
}

/// `cf` is no unit of the plan, because the read-only file declares it too
/// (WP-689).
/// It moves with its opening, and nothing can make it stay: only `unrelated`
/// does, and the image is rejected again.
fn c_linkage(name: &str, standard: &str, otherwise: u8) -> Run {
    let dep = "namespace acme { extern \"C\" int cf(int, int = 3); }\n";
    let main = format!(
        "#include \"dep/dep.h\"
namespace legacy {{ extern \"C\" int cf(int x, int y) {{ return x + y; }} }}
namespace app {{ template <class T> int f(T t) {{
  if constexpr (requires {{ legacy::cf(t); }}) return {otherwise}; else return 4; }} }}
int main() {{ return app::f(1); }}
{UNRELATED}"
    );
    let run = |rounds, mark: &str| {
        let tag = format!("wp584-c-linkage-{name}-{mark}-{standard}");
        run_within(standard, rounds, &tag, &main, &[("dep/dep.h", dep)], "")
    };
    let stays = &["finding: DerivedChanged: all of m.cpp: legacy::unrelated()"];
    first_answer(standard, &Then { stop: "rejected", stays, value: 4 }, parts, run)
}

/// The judge itself rejects the reader, by what changed.
fn stopped_by_the_judge(run: &Run, name: &str) {
    let left = first_rows(run);
    assert!(!left.is_empty(), "{name}");
    assert!(left.iter().all(|(why, _)| *why == "finding"), "{name}: {left:?}");
    let c = control_at(&run.summary, SPENT[0]);
    assert!(rows(c, "stopped_by_verify_alone").is_empty(), "{name}: {c:?}");
}

/// The default argument of the C function's other declaration comes into
/// view with the move, so a `requires` in a template changes its answer.
/// The program returned 4, and the image 3. The changed answer is a row of
/// the template, and the judge refuses it (WP-609).
#[test]
fn wp584_a_changed_requires_answer_of_a_c_function_is_not_published() {
    let _back_out = one_pass::back_out_by_compiler();
    for standard in ["c++20", "c++23"] {
        let run = c_linkage("wrong", standard, 3);
        stopped_by_the_judge(&run, "c linkage");
        assert_eq!(judged_values(&run, standard), [Some(4), Some(3)], "{standard}");
    }
}

/// The same without C linkage: 4 for 9.
#[test]
fn wp584_a_changed_requires_answer_is_not_published() {
    let _back_out = one_pass::back_out_by_compiler();
    for standard in ["c++20", "c++23"] {
        let run = requires("wrong", standard, 4);
        stopped_by_the_judge(&run, "requires");
        assert_eq!(judged_values(&run, standard), [Some(9), Some(4)], "{standard}");
    }
}

/// A STATED LIMIT, not wanted behaviour. This image is right, since both
/// answers of the `requires` return 4. The judge refuses the changed answer
/// and does not see that nothing depends on it.
#[test]
fn wp584_limit_a_right_image_that_joins_a_c_function_is_not_published() {
    let _back_out = one_pass::back_out_by_compiler();
    for standard in ["c++20", "c++23"] {
        let run = c_linkage("right", standard, 4);
        stopped_by_the_judge(&run, "equal answers");
        assert_eq!(judged_values(&run, standard), [Some(4), Some(4)], "{standard}");
    }
}

/// A STATED LIMIT, not wanted behaviour. This image is right, since both
/// answers of the `requires` return 9. The judge refuses the changed answer
/// and does not see that nothing depends on it.
#[test]
fn wp584_limit_a_right_image_that_verify_does_not_accept_is_not_published() {
    let _back_out = one_pass::back_out_by_compiler();
    for standard in ["c++20", "c++23"] {
        let run = requires("right", standard, 9);
        stopped_by_the_judge(&run, "equal answers");
        assert_eq!(judged_values(&run, standard), [Some(9), Some(9)], "{standard}");
    }
}

/// One overload is read-only and stays, so the set's other members cannot
/// move away from it. The gate that all modes share refuses this one.
#[test]
fn wp584_a_set_of_which_a_part_stays_is_not_published() {
    let _back_out = one_pass::back_out_by_compiler();
    let dep = "namespace legacy { inline long h(long) { return 7; } }\n";
    let main = format!(
        "#include \"dep/dep.h\"
namespace other {{ inline int h(double) {{ return 2; }} }}
namespace legacy {{ inline int h(int) {{ return 1; }} using other::h; }}
template <class T> int call(T (*)(T), long) {{ return 7; }}
int call(int (*)(int), int) {{ return 8; }}
int main() {{ return call(legacy::h, 1L); }}
{UNRELATED}"
    );
    let run = |rounds, mark: &str| {
        let tag = format!("wp584-part-stays-{mark}");
        migrate_within(rounds, &tag, &main, &[("dep/dep.h", dep)], "", ONE_PASS, None)
    };
    let run = first_answer(
        "c++23",
        &Then {
            stop: "base_verified",
            stays: &[
                "finding: Changed: all of m.cpp: legacy::h; legacy::h(int); legacy::unrelated()",
            ],
            value: 8,
        },
        parts,
        run,
    );
    // The reader itself found another function at the call.
    let mut left = first_rows(&run);
    left.sort_unstable();
    assert_eq!(left, [("binding", true), ("finding", true)]);
    assert!(rows(control_at(&run.summary, "budget"), "stopped_by_verify_alone").is_empty());
    let text = fs::read_to_string(run.root.join("stdout")).unwrap();
    let (file, lo) = (run.root.join("src/m.cpp"), main.find("call(legacy::h").unwrap());
    let file = file.display();
    let first =
        format!("judged control: budget_exhausted, 1 judgment(s)\nrejected {file} rows=2\n");
    assert!(text.contains(&first), "{text}");
    for why in ["binding", "finding"] {
        assert!(text.contains(&format!("\n  {why} at {file}:{lo}\n")), "{text}");
    }
}

const TYPE: &str = "namespace legacy { struct A {}; }\n";
const GENERIC: &str = "namespace legacy { template <class T> int f(T) { return 4; } }\n";
const CALL: &str = "namespace legacy { template <class T> int call(T x) { return f(x); } }\n";
const LATER: &str = "namespace legacy { inline int f(A) { return 9; } }\n";
const STAY: &str = "stay legacy::call\nstay legacy::A\n";

fn lookup(rounds: u64, name: &str, parts: &[&str], dep: &str, policy: &str) -> Run {
    lookup_with(rounds, name, parts, dep, policy, ONE_PASS)
}

fn lookup_with(
    rounds: u64,
    name: &str,
    parts: &[&str],
    dep: &str,
    policy: &str,
    options: &[&str],
) -> Run {
    let main = format!(
        "#include \"dep/dep.h\"\n{TYPE}{}int main() {{ return legacy::call(legacy::A{{}}); }}\n",
        parts.concat()
    );
    let tag = format!("wp584-lookup-{name}");
    migrate_within(rounds, &tag, &main, &[("dep/dep.h", dep)], policy, options, None)
}

/// The first answer of such a run. In the end every mover of the file stays.
fn lost_lookup(name: &str, text: &[&str], dep: &str, policy: &str, stays: &str) -> Run {
    lost_lookup_with(name, text, dep, policy, stays, ONE_PASS)
}

fn lost_lookup_with(
    name: &str,
    text: &[&str],
    dep: &str,
    policy: &str,
    stays: &str,
    options: &[&str],
) -> Run {
    let run = |rounds, mark: &str| {
        lookup_with(rounds, &format!("{name}-{mark}"), text, dep, policy, options)
    };
    first_answer("c++23", &Then { stop: "base_verified", stays: &[stays], value: 9 }, parts, run)
}

/// Only the argument's namespace leads the kept call to the later overload.
/// With the overload moved it calls the generic one: 9 before, 4 after.
#[test]
fn wp584_a_kept_call_that_loses_its_overload_is_not_published() {
    let _back_out = one_pass::back_out_by_compiler();
    // The generic one is read-only, so the first image parses.
    let run =
        lost_lookup("read-only", &[CALL, LATER], GENERIC, STAY, "emitted: legacy::f(legacy::A)");
    stopped_by_the_judge(&run, "later overload");

    // With the generic one moved as well, the kept call names nothing.
    let run = lost_lookup(
        "later",
        &[GENERIC, CALL, LATER],
        "",
        STAY,
        "diagnostic: use of undeclared identifier 'f': \
         all of m.cpp: legacy::f; legacy::f(legacy::A)",
    );
    let left = first_rows(&run);
    assert!(left.iter().any(|(why, _)| *why == "diagnostic"), "{left:?}");
}

/// A STATED LIMIT, not wanted behaviour. The second program has a right image,
/// which returns 9 as it does. It needs a `using` declaration that lets the
/// kept call find the moved template. The ladder loop adds one as a repair.
/// The control only chooses among the steps of the sites, and has none here.
/// In the first the kept call still finds the overload through its argument:
/// the records alone reject that too, and the compiled code is the same.
#[test]
fn wp584_limit_an_image_that_needs_a_new_declaration_is_not_published() {
    let _back_out = one_pass::back_out_by_compiler();
    let type_moves = [GENERIC, CALL, LATER];
    let run = lookup(5, "type-moves-compared", &type_moves, "", "stay legacy::call\n");
    assert_eq!(get_str(control(&run.summary), "stop"), Some("published"), "{}", run.patch);
    assert!(run.patch.contains("return legacy::call(acme::A{});"), "{}", run.patch);
    same_value("c++23", &run.root, &run.summary, 9);
    let run = lost_lookup_with(
        "type-moves",
        &type_moves,
        "",
        "stay legacy::call\n",
        "finding: Changed: all of m.cpp: legacy::A; legacy::f; legacy::f(legacy::A)",
        &[ONE_PASS[0], "--records-only"],
    );
    let left = first_rows(&run);
    assert!(left.iter().any(|(why, _)| *why == "finding"), "{left:?}");

    let run = lost_lookup(
        "earlier",
        &[GENERIC, LATER, CALL],
        "",
        STAY,
        "diagnostic: use of undeclared identifier 'f': \
         all of m.cpp: legacy::f; legacy::f(legacy::A)",
    );
    let left = first_rows(&run);
    assert!(left.iter().any(|(why, _)| *why == "diagnostic"), "{left:?}");
}

/// The type moves together with its overload, and the kept call still
/// finds it. No reader is unverified, and the image is published.
#[test]
fn wp584_a_kept_call_that_keeps_its_overload_is_published() {
    let run = lookup(5, "both", &[CALL, LATER], GENERIC, "stay legacy::call\n");
    let c = control(&run.summary);
    assert_eq!(get_str(c, "stop"), Some("published"), "{c:?}");
    assert!(run.patch.contains("+namespace acme { inline int f(A)"), "{}", run.patch);
    assert!(rows(c, "unverified").is_empty());
}

/// The twin: this reader is `unverified` for a pending ownership row that
/// is no one's fault, and verify accepts its comparison. It publishes, and
/// the summary lists the reader.
#[test]
fn wp584_a_reader_with_only_a_pending_ownership_row_is_accepted() {
    let dep = "#ifdef Y_H
#define DEP_SKIP_Y 1
#endif
#ifndef DEP_SKIP_Y
#include \"missing.h\"
namespace depns { int off(); }
#endif
namespace depns { void consume(int); }
";
    let other = "#define Y_H 1\n#include \"dep/d.h\"\nint main(){return 0;}\n";
    let extra = [("b.cpp", other), ("dep/d.h", dep)];
    let main = "namespace legacy { int spare(){return 1;} }\n";
    let run = migrate("wp584-ownership", main, &extra, "", ONE_PASS, None);
    let c = control(&run.summary);
    assert_eq!(get_str(c, "stop"), Some("published"), "{c:?}");
    assert!(run.patch.contains("+namespace acme { int spare"), "{}", run.patch);
    assert!(rows(c, "stopped_by_verify_alone").is_empty());
    let [reader] = rows(c, "unverified") else { panic!("{c:?}") };
    assert!(get_str(reader, "main").unwrap().ends_with("/b.cpp"));
    assert_eq!(get_str(reader, "reasons"), Some("ownership"));
    assert_eq!(reader.get("accepted"), Some(&Value::Bool(true)));
}

/// The string of a macro argument changes its spelling with the move. That
/// is accepted, also where the call that takes it depends on a template
/// parameter and its conversion is only decided at instantiation (WP-526).
#[test]
fn wp584_a_string_in_a_dependent_call_changes_with_its_argument() {
    let main = |callee: &str| {
        format!(
            "namespace legacy {{ struct S {{ const char *p; S(const char *q) : p(q) {{}} }}; }}
int rep(const char *, int x) {{ return x; }}
#define ONE(x) rep(#x, x)
template <class HE> int hw(legacy::S s) {{ return s.p[0]; }}
template <class T> struct P {{ int run() {{ return ONE({callee}(legacy::S(\"123\"))); }} }};
int main() {{ return P<int>().run(); }}
"
        )
    };
    for (callee, name) in [("hw<T>", "dependent"), ("hw<int>", "twin")] {
        for (mode, options) in [("engine", ONE_PASS), ("ladders", LADDERS)] {
            let tag = format!("wp584-string-{name}-{mode}");
            let run = migrate(&tag, &main(callee), &[], "", options, None);
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            assert_eq!(run.code, i32::from(b'1'), "{tag}");
            if mode == "engine" {
                // The digest accepts the reader although the text of the argument is another.
                let texts = run.summary.get("accepted_spelled_text").unwrap();
                assert_eq!(["readers", "rows"].map(|key| get_u64(texts, key)), [Some(1); 2]);
                let [text] = rows(texts, "items") else { panic!("{tag}: {texts:?}") };
                assert_eq!(get_str(text, "name"), Some("P<int>::run()"), "{tag}");
            }
            let call = format!("{callee}(acme::S(\"123\"))");
            assert!(run.patch.contains(&call), "{tag}: {}", run.patch);
            assert!(!run.patch.contains("using ::acme::S;"), "{tag}: {}", run.patch);
        }
    }
}

/// STATED LIMITS. The macro body opens `legacy` for a helper, and its
/// argument for a function that finds the helper through a directive. The
/// image renames the first opening alone. The ladder loop pins an entity
/// there and publishes a right image, but the kept directive is not in the
/// agreement of the run, so a separate verify refuses it. The control cannot
/// pin and publishes nothing. Both errors have a place, the second one since
/// WP-898: the refused place at the invocation.
#[test]
fn wp584_limit_a_directive_in_a_macro_that_opens_the_source_namespace() {
    let _back_out = one_pass::back_out_by_compiler();
    let source =
        "#define B(N1) namespace legacy { namespace q2 { inline int dr() { return 5; } } } \
namespace N1 { using namespace q2; inline int gr() { return dr(); } }
B(legacy)
namespace legacy { inline int w() { return 5; } }
int main() { return legacy::gr() - legacy::w(); }
";
    for standard in ["c++17", "c++20", "c++23"] {
        let tag = format!("wp584-directive-{standard}");
        let run = |rounds: u64, mark: &str| {
            let (tag, flag) = (format!("{tag}-{mark}"), format!("-std={standard}"));
            migrate_limited(&rounds.to_string(), &[&flag], &tag, source, &[], "", ONE_PASS)
        };
        let then = Then {
            stop: "refusal_free",
            stays: &["diagnostic: legacy::gr(); diagnostic: legacy::q2::dr()"],
            value: 0,
        };
        let run = first_answer(standard, &then, parts, run);
        let mut left = first_rows(&run);
        left.sort_unstable();
        assert_eq!(left, [("diagnostic", true), ("diagnostic", true)], "{standard}");

        let tag = format!("wp584-directive-pin-{standard}");
        let run = migrate_at(standard, &tag, source, &[], "", &["--site-ladders"], None);
        assert_eq!((run.stop(), run.code), ("refusal_free", 0), "{standard}");
        assert!(run.patch.contains("+namespace acme { inline int w()"), "{}", run.patch);
        let src = run.root.join("src");
        let (store, db) = (run.root.join("store"), src.join("compile_commands.json"));
        let path = |p: &Path| p.to_str().unwrap().to_owned();
        let (code, out, err) = run_slip_env(
            &os(&["parse", "-j", "1", "--db", &path(&db), "--store", &path(&store)]
                .into_iter()
                .chain(["--owned", &path(&src)])
                .collect::<Vec<_>>()),
            None,
        );
        assert_eq!(code, 0, "{out}\n{err}");
        let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap();
        let overlay = get_str(&run.summary, "overlay").unwrap();
        let declared = path(&run.root.join("declared.decl"));
        let mut verify = os(&["verify", "--round", "1", "-j", "1", "--plan", plan]);
        let more = ["--overlay", overlay, "--store", &path(&store), "--declared", &declared];
        verify.extend(os(&more));
        let (code, out, err) = run_slip_env(&verify, None);
        assert_ne!(code, 0, "{standard}: {out}\n{err}");
        assert!(out.contains("stale rule 0 direct 1"), "{standard}: {out}\n{err}");
    }
}
