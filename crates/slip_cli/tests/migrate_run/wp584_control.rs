//! WP-584. The judged control publishes an image that one comparison
//! accepted whole, or none. It never pins.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::wp571_split::{Run, migrate, programs};
use super::*;

const JUDGED: &[&str] = &["--judged-control"];

fn control(summary: &Value) -> &Value {
    assert_eq!(get_u64(summary, "pins_added"), Some(0));
    // The control plans once, whatever it finds.
    assert_eq!(rows(summary, "rounds").len(), 1);
    let c = report(summary).get("judged_control").unwrap();
    assert_eq!(get_str(c, "forward_stop"), Some("nothing_to_propose"), "{c:?}");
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
/// its reason and whether a site is named.
fn unpublished<'a>(summary: &'a Value, patch: &str, main: &str) -> Vec<(&'a str, bool)> {
    let c = control(summary);
    assert_eq!(get_str(c, "stop"), Some("rejected"), "{c:?}");
    assert_eq!(get_str(summary, "stop_reason"), Some("rejected"));
    assert_eq!(summary.get("overlay"), Some(&Value::Null));
    assert!(patch.is_empty(), "{patch}");
    assert!(rows(summary.get("sides").unwrap(), "movers").is_empty());
    let [reader] = rows(c.get("unpublished").unwrap(), "readers") else { panic!("{c:?}") };
    assert!(get_str(reader, "main").unwrap().ends_with(main), "{reader:?}");
    assert_eq!(rows(c, "failure_readers"), std::slice::from_ref(reader.get("observer").unwrap()));
    let row = |r: &'a Value| (get_str(r, "reason").unwrap(), !rows(r, "sites").is_empty());
    rows(reader, "rows").iter().map(row).collect()
}

fn run(tag: &str, source: &str, extra: &[(&str, &str)]) -> (Value, String) {
    let root = test_root(tag);
    let summary = run_with_options(&root, "40", source, "", extra, JUDGED);
    (summary, fs::read_to_string(root.join("final.patch")).unwrap_or_default())
}

const USE: &str = "namespace legacy { int k(){return 7;} }
namespace other { namespace acme { int k(); } }
using namespace other;
int g(){return legacy::k();}
";

/// `acme::` is ambiguous at the call, so its reader rejects two spellings
/// before the third.
#[test]
fn wp584_steps_reach_the_spelling_every_reader_accepts() {
    let run = migrate("wp584-steps", USE, &[("b.cpp", "int main() {}\n")], "", JUDGED, None);
    let c = control(&run.summary);
    assert_eq!(get_str(c, "stop"), Some("published"), "{c:?}");
    assert_eq!(run.stop(), "refusal_free");
    assert_eq!(get_u64(c, "judgments"), Some(3));
    assert_eq!(steps(c), ["accepted", "withdrawn"]);
    assert!(c.get("unpublished").is_none());
    assert!(run.patch.contains("+int g(){return ::acme::k();}"), "{}", run.patch);
    run.sides_agree();
}

/// One reader that no step can help holds back the image of all.
#[test]
fn wp584_a_rejected_reader_stops_the_run_without_an_image() {
    let source = "namespace acme { int f(int x){return x;} }
namespace legacy { int f(long x){return x;} }
#define FUN ::legacy::f
int main(){return FUN(0);}
namespace legacy { struct S {}; int other(S) { return 1; } }
";
    let (summary, patch) = run("wp584-conversion", source, &[("c.cpp", USE)]);
    assert_eq!(unpublished(&summary, &patch, "/m.cpp"), [("finding", false)]);
    assert_eq!(steps(control(&summary)), ["accepted", "withdrawn"]);
}

/// The only candidate is the original spelling, and the reader rejects it.
/// The ladder loop pins here. The control has no step left and stops.
#[test]
fn wp584_no_rung_left_is_a_stop_and_not_a_pin() {
    let source = "namespace legacy { int f() { return 0; } }
#define DISCARD_PASTE(...)
#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) x)
int main() { return XX(legacy::f()); }
namespace legacy { struct S {}; int other(S) { return 1; } }
";
    let (summary, patch) = run("wp584-pin", source, &[]);
    assert_eq!(unpublished(&summary, &patch, "/m.cpp"), [("diagnostic", true)]);
    assert_eq!(get_u64(control(&summary), "judgments"), Some(1));
    assert!(steps(control(&summary)).is_empty());
}

/// A directive without a moving subject may go back to its own spelling.
/// That parses, and the reader's next rejection is another one.
#[test]
fn wp584_the_original_spelling_is_a_step_without_a_moving_subject() {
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
    let (summary, patch) = run("wp584-follower", source, &extra);
    let left = unpublished(&summary, &patch, "/m.cpp");
    assert!(!left.is_empty() && left.iter().all(|(why, _)| *why == "finding"), "{left:?}");
    let c = control(&summary);
    assert_eq!(get_u64(c, "judgments"), Some(3));
    let last = rows(c, "generations").last().unwrap();
    assert_eq!(rows(&rows(last, "trials")[0], "changed").len(), 1);
}

/// Each reader of these images agrees with its own pre-image, but the
/// program does not link. The reader that saw the split is charged, the
/// search goes on, and `migrate` links whatever is published.
#[test]
fn wp584_a_split_entity_rejects_its_reader() {
    programs(|name, main, extra, define, planned| {
        let run: Run = migrate(&format!("wp584-{name}"), main, extra, "", JUDGED, define);
        run.sides_agree();
        if planned {
            assert_eq!(run.stop(), "base_verified", "{name}");
            assert_eq!(get_str(control(&run.summary), "stop"), Some("published"));
            assert!(run.patch.is_empty(), "{name}: {}", run.patch);
            return;
        }
        let reader = unpublished(&run.summary, &run.patch, "/m.cpp");
        assert_eq!(reader, [("split", true)], "{name}");
        let c = control(&run.summary);
        assert_eq!(steps(c), ["accepted", "withdrawn"], "{name}");
        let [issue] = rows(c.get("unpublished").unwrap(), "issues") else { panic!("{c:?}") };
        assert_eq!(get_str(issue, "cause"), Some("split"));
        assert_eq!(get_str(issue, "name"), Some("legacy::f()"));
        assert_eq!(issue.get("pin"), Some(&Value::Null));
    });
}

/// Two directives claim one name under this rule, so one reader has no plan
/// at all. It is judged and rejected. The other readers go on to their own
/// answers, and only the missing plan holds back the image.
#[test]
fn wp584_a_reader_without_a_plan_is_rejected_and_the_others_go_on() {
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
    let options = ["--judged-control", "--from", "legacy::sys", "--to", "legacy::msys"];
    let run = |tag: &str, main: &str| {
        let root = test_root(tag);
        let main = format!("#include \"a.h\"\n{main}int main() {{ return g(); }}\n");
        let summary = run_with_options(&root, "20", &main, "", &extra, &options);
        (summary, fs::read_to_string(root.join("final.patch")).unwrap_or_default())
    };
    let programs = [
        ("global", format!("{directives}int g() {{ return f(); }}\n")),
        ("qualuse", format!("{directives}int g() {{ return sys::f(); }}\n")),
        (
            "withext",
            format!(
                "namespace legacy {{ int h() {{ return 0; }} }}\n{directives}\
                 int g() {{ return f() + h(); }}\n"
            ),
        ),
    ];
    for (name, main) in programs {
        let (summary, patch) = run(&format!("wp584-unplanned-{name}"), &main);
        let left = unpublished(&summary, &patch, "/m.cpp");
        assert_eq!(left.iter().filter(|row| **row == ("map_failed", false)).count(), 1, "{left:?}");
        assert!(left.contains(&("diagnostic", false)), "{name}: {left:?}");
        assert_eq!(steps(control(&summary)), ["accepted", "withdrawn"], "{name}");
    }
    let (summary, patch) = run("wp584-unplanned-twin", "int g() { return legacy::sys::f(); }\n");
    assert_eq!(get_str(control(&summary), "stop"), Some("published"));
    assert_eq!(steps(control(&summary)), ["accepted", "withdrawn"]);
    for line in ["int q() { return legacy::msys::f(); }", "msys { int moved() { return 2; } } }"] {
        assert!(patch.lines().any(|l| l.starts_with('+') && l.ends_with(line)), "{patch}");
    }
}
