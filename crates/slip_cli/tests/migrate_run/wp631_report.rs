//! What a run reports when the start-up gate ends it, beside the same run with
//! the finding accepted (`spec/landed/migrate/WP-631.md`).

use super::*;

/// The text of `USE` cannot be rewritten, because the new name is its
/// parameter. The ladders leave an alias in `legacy` for it.
const ALIASED: Program = Program {
    header: CLASS,
    units: &[(
        "m.cpp",
        r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; inline int Name(){ return 42; } }
#define USE(acme) legacy::Name
int x=hit(legacy::E{},0);
int a=next();
int q=X<long>::m;
int z=sizeof(C<int>);
int main(){ return a*16+X<int>::m*4+X<long>::m+USE(arg)(); }
"#,
    )],
};

fn at<'a>(mut value: &'a Value, path: &str) -> &'a Value {
    for part in path.split('.') {
        value = match part.parse::<usize>() {
            Ok(i) => &value.as_array().unwrap_or_else(|| panic!("{path}"))[i],
            Err(_) => value.get(part).unwrap_or_else(|| panic!("{path}: no {part}")),
        };
    }
    value
}

fn count(value: &Value, path: &str) -> usize {
    at(value, path).as_array().unwrap_or_else(|| panic!("{path}")).len()
}

fn run(tag: &str, program: Program, standard: &str, options: &[&str]) -> (Ran, Value) {
    let root = written(tag, program, standard);
    let [rounds, declared] = ["rounds", "declared"].map(|n| root.join(n));
    let mut all = vec!["--rounds-dir", rounds.to_str().unwrap()];
    all.extend(["--declared", declared.to_str().unwrap()]);
    all.extend(options);
    let ran = Ran::again(root, program, standard, &all);
    let last = count(&ran.summary, "rounds");
    let record = fs::read(ran.root.join(format!("rounds/round-{last}.json"))).unwrap();
    let record = json::parse(&record).unwrap();
    for field in ["stop_reason", "edits", "edit_set_id", "edit_set_state", "movers"] {
        assert_eq!(
            record.get(field),
            Some(at(&ran.summary, &format!("rounds.{}.{field}", last - 1)))
        );
    }
    (ran, record)
}

/// The second parses are in the run's cost.
#[track_caller]
fn assert_measured(ran: &Ran) {
    let phase = at(&ran.summary, "phases.startup_order");
    for field in ["wall_ns", "peak_rss_max", "peak_rss_sum"] {
        assert!(get_u64(phase, field).unwrap() > 0, "{field}: {phase:?}");
    }
}

#[test]
fn a_refused_run_reports_that_nothing_moved() {
    let int = |n: i128| Value::Int(n);
    let text = |s: &str| Value::Str(s.to_owned());
    for standard in STANDARDS {
        for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
            let ladders = mode == "-ladders";
            let (ran, round) = run(&format!("report{mode}"), CLASS_ASKED, standard, options);
            ran.assert_refused(ORDER);
            assert_measured(&ran);
            let s = &ran.summary;
            for (path, value) in [
                ("plan_state", text("incomplete")),
                ("units.0.edited", Value::Bool(false)),
                (
                    "units.0.final_refusal_reasons",
                    Value::Array(vec![text("edit_set_refused:startup_order_unproven")]),
                ),
                ("sides.movers", Value::Array(vec![])),
                ("stayer_census.movers", int(0)),
                ("stayer_census.stayers", int(1)),
                ("stayer_census.by_rule.stop:startup_order_unproven", int(1)),
            ] {
                assert_eq!(at(s, path), &value, "{path} {mode} {standard}");
            }
            assert_eq!(count(s, "sides.stayers"), 1);
            for (path, value) in [
                ("stop_reason", text("startup_order_unproven")),
                ("edits", int(0)),
                ("edit_set_id", Value::Null),
                ("edit_set_state", Value::Null),
                ("movers", int(0)),
                ("stayers", int(1)),
                ("attempted.movers", int(1)),
            ] {
                assert_eq!(at(&round, path), &value, "{path} {mode} {standard}");
            }
            assert!(!ran.root.join("declared").exists());
            assert!(ran.stdout.contains("moved 0/1 (startup_order_unproven)"), "{}", ran.stdout);
            let share = "0 movers, 1 stayers, old_spelling_aliases=true alias_count=0, 0.0% moved";
            assert_eq!(ran.stdout.contains(share), ladders, "{}", ran.stdout);

            let accept = [options, &["--allow-startup-order", "SRC/m.cpp"]].concat();
            let (ran, round) = run(&format!("report-ok{mode}"), CLASS_ASKED, standard, &accept);
            ran.assert_published("accepted");
            assert_measured(&ran);
            let s = &ran.summary;
            assert_eq!(at(s, "units.0.edited"), &Value::Bool(true));
            assert_eq!(count(s, "units.0.final_refusal_reasons"), 0);
            assert_eq!(count(s, "sides.movers"), 1);
            assert_eq!(at(&round, "stop_reason"), &text("refusal_free"));
            assert_eq!(at(&round, "edits"), &int(2));
            assert_eq!(at(&round, "movers"), &int(1));
            assert!(ran.root.join("declared").exists());
        }
    }
}

#[test]
fn a_refused_run_reports_no_alias() {
    let round = |ran: &Ran, list: &str| -> usize {
        at(&ran.summary, "rounds.0.site_ladders")
            .get(list)
            .map_or(0, |v| v.as_array().unwrap().len())
    };
    for standard in STANDARDS {
        let (ran, _) = run("alias", ALIASED, standard, LADDERS);
        ran.assert_refused(ORDER);
        assert_eq!(get_u64(&ran.summary, "alias_count"), Some(0));
        assert_eq!((round(&ran, "aliases"), round(&ran, "dropped_aliases")), (0, 1));

        let accept = [LADDERS, &["--allow-startup-order", "SRC/m.cpp"]].concat();
        let (ran, _) = run("alias-ok", ALIASED, standard, &accept);
        ran.assert_published("accepted");
        assert_eq!(get_u64(&ran.summary, "alias_count"), Some(1));
        assert_eq!((round(&ran, "aliases"), round(&ran, "dropped_aliases")), (1, 0));
    }
}

/// `legacy::hit` stays in the read-only header, and only before the move does
/// the lookup consider it. The finding names a variable of the pre-image.
#[test]
fn a_finding_names_what_only_the_image_before_starts() {
    const BEFORE: Program = Program {
        header: next!("namespace legacy{ int hit(const B&,C<int>); } namespace acme{ }\n"),
        units: ASKED,
    };
    const ASKED: &[(&str, &str)] = &[(
        "m.cpp",
        r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
int x=hit(legacy::E{},0);
int main(){ return 0; }
"#,
    )];
    for standard in STANDARDS {
        let ran = Ran::new("before", BEFORE, standard, &[]);
        ran.assert_refused(&["m.cpp: order_sensitive"]);
        assert_eq!(strs(ran.row(0), "variables"), ["X<int>::m"]);
    }
}

/// Without an edit the gate has nothing to ask, and it cannot say that an
/// acceptance is unused.
#[test]
fn a_run_without_the_gate_says_nothing_of_the_acceptances() {
    const NOTHING: Program = Program {
        header: next!("namespace legacy{ } namespace acme{ }\n"),
        units: &[("m.cpp", "#include \"dep/d.h\"\nint main(){ return X<int>::m; }\n")],
    };
    for standard in STANDARDS {
        for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
            let accept = ["--allow-startup-order", "SRC", "--allow-startup-constant", "SRC=X::m"];
            let options = [options, &accept].concat();
            let ran = Ran::new(&format!("no-gate{mode}"), NOTHING, standard, &options);
            assert_eq!(ran.state(), "not_run");
            assert_eq!(ran.patch(), "");
            assert_eq!(count(ran.gate(), "allowed"), 1);
            assert_eq!(count(ran.gate(), "unused"), 0);
            assert_eq!(at(ran.gate(), "constants.0.state"), &Value::Null);
            assert!(!ran.stdout.contains("unused"), "{}", ran.stdout);
        }
    }
}
