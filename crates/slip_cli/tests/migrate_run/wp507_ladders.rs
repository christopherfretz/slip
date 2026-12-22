//! Same commands, dependency and publication checks as WP-477, now
//! through the optional ladder driver and its single public round.
use super::*;

const LADDERS: &[&str] = &["--site-ladders", "--judge-rounds", "4"];

fn collision(tag: &str, a: &str, b: &str, dep: &str) {
    let (patch, summary) = compare(tag, a, b, dep, None, None, LADDERS);
    published(&patch, &summary, 1, 1);
    assert!(!patch.contains("+namespace acme { int hook"), "{patch}");
    assert!(!patch.contains("+namespace acme { template"), "{patch}");
    let [round] = rounds_of(&summary) else { panic!("{summary:?}") };
    let [first, last] = rows(round, "judge_passes") else { panic!("{round:?}") };
    assert_ne!(first.get("overlay"), last.get("overlay"));
    assert_eq!(last.get("overlay"), summary.get("overlay"));
    assert!(rows(&summary, "frozen_observers").is_empty());
    let [issue] = rows(&summary, "refutations") else { panic!("{summary:?}") };
    assert_eq!(get_str(issue, "cause"), Some("ownership_merge"));
    assert_eq!(issue.get("entity"), issue.get("made_key"));
    assert_ne!(issue.get("entity"), issue.get("key"));
    assert_eq!(issue.get("pin"), issue.get("entity"));
    assert_eq!(
        rows(summary.get("sides").unwrap(), "stayers"),
        std::slice::from_ref(issue.get("entity").unwrap())
    );
    let pinned = summary.get("stayer_census").unwrap().get("pinned_by_class").unwrap();
    assert_eq!(get_u64(pinned, "ownership_merge"), Some(1));
    assert_eq!(get_u64(round.get("publication").unwrap(), "pins_added"), Some(1));
    for (side, suffix) in [("made", "/m.cpp"), ("fixed", "/dep/d.h")] {
        let place = issue.get(side).unwrap();
        assert!(get_str(place, "file").unwrap().ends_with(suffix));
        assert_eq!(get_u64(place, "line"), Some(1));
        assert!(get_u64(place, "column").unwrap() > 0);
    }
}

#[test]
fn wp507_dependency_merge_steps_only_the_made_entity() {
    collision("ladder-merge", HOOK, INCLUDE, DEP);
    collision("ladder-call", HOOK, &format!("{INCLUDE}int read(){{return acme::hook(1);}}\n"), DEP);
}

#[test]
fn wp507_template_has_the_same_cross_reader_gate() {
    collision(
        "ladder-template",
        "namespace legacy { template<class T> T id(T x){return x;} }\n",
        INCLUDE,
        "namespace acme { template<class T> T id(T); }\n",
    );
}

#[test]
fn wp507_split_stays_and_distinct_overload_moves() {
    let (patch, summary) = compare(
        "ladder-split",
        HOOK,
        INCLUDE,
        "namespace legacy { int hook(int); }\n",
        None,
        None,
        LADDERS,
    );
    published(&patch, &summary, 1, 1);
    assert!(!patch.contains("+namespace acme { int hook"), "{patch}");
    assert!(rows(&summary, "refutations").is_empty());
    assert_eq!(get_u64(&summary, "pins_added"), Some(0));
    let census = summary.get("stayer_census").unwrap();
    assert_eq!(get_u64(census.get("by_rule").unwrap(), "S1:dependency"), Some(1));
    let (patch, summary) = compare(
        "ladder-overload",
        HOOK,
        INCLUDE,
        "namespace acme { int hook(long); }\n",
        None,
        None,
        LADDERS,
    );
    published(&patch, &summary, 2, 0);
    assert!(patch.contains("+namespace acme { int hook"), "{patch}");
    assert!(rows(&summary, "refutations").is_empty());
    assert_eq!(get_u64(&summary, "pins_added"), Some(0));
}

#[test]
fn wp507_merge_leaves_the_other_member_of_the_opening_free() {
    let source = "namespace legacy { int hook(int x){return x;} int beside(){return 1;} }\n";
    let (patch, summary) = compare("ladder-shared", source, INCLUDE, DEP, None, None, LADDERS);
    published(&patch, &summary, 2, 1);
    let words = patch.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains("namespace legacy { int hook(int x)"), "{words}");
    assert!(words.contains("namespace acme { int beside()"), "{words}");
    let [issue] = rows(&summary, "refutations") else { panic!("{summary:?}") };
    assert_eq!(issue.get("pin"), issue.get("made_key"));
}

#[test]
fn wp507_indivisible_declaration_stays_together() {
    let (patch, summary) = compare(
        "ladder-comma",
        "namespace legacy { int hook = 1, sibling = 2; }\n",
        INCLUDE,
        "namespace acme { extern int hook; }\n",
        None,
        None,
        LADDERS,
    );
    published(&patch, &summary, 1, 2);
    assert!(!patch.contains("+namespace acme { int hook"), "{patch}");
    let [issue] = rows(&summary, "refutations") else { panic!("{summary:?}") };
    assert_eq!(issue.get("pin"), issue.get("made_key"));
}

// The first comparison diagnoses the stringized reference. Only after
// pinning its target can the judge see the independent cross-reader issue.
#[test]
fn wp507_late_merge_requires_another_choice_then_a_clean_recheck() {
    let a = format!(
        "{HOOK}namespace legacy {{ int f() {{ return 0; }} }}\n#define XX(x) (#x, x)\nint main() {{ return XX(legacy::f()); }}\n"
    );
    for limit in ["1", "2"] {
        let (patch, summary) = compare(
            &format!("late-{limit}"),
            &a,
            INCLUDE,
            DEP,
            None,
            None,
            &["--site-ladders", "--judge-rounds", limit],
        );
        let r = rounds_of(&summary)[0].get("site_ladders").unwrap();
        let passes = rows(r, "blame");
        let pins = rows(r, "pins");
        let [issue] = rows(&summary, "refutations") else { panic!("{summary:?}") };
        assert_eq!(get_str(&pins[0], "reason"), Some("diagnostic"));
        assert_eq!(pins[0].get("verify_round"), passes[0].get("verify_round"));
        assert_eq!(issue.get("verify_round"), passes[1].get("verify_round"));
        assert_eq!(get_str(issue, "cause"), Some("ownership_merge"));
        if limit == "1" {
            assert_eq!(passes.len(), 2);
            assert_eq!(pins.len(), 1);
            assert_eq!(issue.get("pin"), Some(&Value::Null));
            assert_eq!(get_str(&summary, "stop_reason"), Some("unresolved_ownership"));
            assert_eq!(summary.get("overlay"), Some(&Value::Null));
            assert!(patch.is_empty());
        } else {
            assert_eq!(passes.len(), 3);
            assert_eq!(pins.len(), 2);
            assert_eq!(issue.get("pin"), issue.get("made_key"));
            assert_eq!(pins[1].get("key"), issue.get("pin"));
            assert_eq!(passes[2].get("overlay"), summary.get("overlay"));
            published(&patch, &summary, 1, 2);
            assert!(!patch.contains("+namespace acme { int hook"));
        }
    }
}

#[test]
fn wp507_failed_ordinary_spelling_refutes_its_physical_site() {
    // The two readers use different overloads. Their own calls can both
    // be right while one unconditional spelling obligation is wrong.
    let header = "namespace legacy { inline int f(int){return 0;} inline int f(double){return 1;} }
static int g(){return legacy::f(ARG);}
namespace legacy { inline int myfunc() { return 0; } }
#define XX(x) (#x, x)
inline int useIt() { return XX(legacy::myfunc()); }
";
    for limit in ["1", "4"] {
        let (patch, summary) = compare(
            &format!("spelling-{limit}"),
            "#define ARG 0\n#include \"hook.h\"\n",
            "#define ARG 1.1\n#include \"hook.h\"\n",
            "",
            Some(header),
            None,
            &["--site-ladders", "--judge-rounds", limit],
        );
        let r = rounds_of(&summary)[0].get("site_ladders").unwrap();
        let [issue] = rows(&summary, "refutations") else { panic!("{summary:?}") };
        assert_eq!(get_str(issue, "cause"), Some("spelling"));
        assert_eq!(get_str(issue, "why"), Some("denotes_other"));
        assert_eq!(issue.get("entity"), issue.get("key"));
        assert_eq!(issue.get("verify_round"), rows(r, "blame")[1].get("verify_round"));
        let lo = header.find("legacy::f(").unwrap() as u64;
        let at = rows(r, "sites").iter().find(|row| get_u64(row, "lo") == Some(lo)).unwrap();
        assert_eq!(rows(at, "refutations")[0].get("verify_round"), issue.get("verify_round"));
        if limit == "1" {
            assert_eq!(get_str(&summary, "stop_reason"), Some("unresolved_spelling"));
            assert_eq!(issue.get("pin"), Some(&Value::Null));
            assert_eq!(summary.get("overlay"), Some(&Value::Null));
            assert!(patch.is_empty());
        } else {
            assert_eq!(issue.get("pin"), issue.get("key"));
            assert!(!patch.contains("acme::f"), "{patch}");
            published(&patch, &summary, 1, 3);
        }
    }
}

#[test]
fn wp507_two_collisions_one_opening_keep_the_intervening_mover() {
    let source = "namespace legacy { int hook(int x){return x;} int beside(){return 1;} int second(){return 2;} }\n";
    let dep = "namespace acme { int hook(int); int second(); }\n";
    let (patch, summary) = compare("ladder-double", source, INCLUDE, dep, None, None, LADDERS);
    published(&patch, &summary, 2, 2);
    let words = patch.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains("namespace legacy { int hook(int x)"), "{words}");
    assert!(words.contains("namespace acme { int beside()"), "{words}");
    assert!(words.contains("namespace legacy { int second()"), "{words}");
    let [a, b] = rows(&summary, "refutations") else { panic!("{summary:?}") };
    assert_ne!(a.get("entity"), b.get("entity"));
    for issue in [a, b] {
        assert_eq!(issue.get("pin"), issue.get("made_key"));
    }
}

// The only two readers of hook.h hit the diagnostic limit at unedited
// stringized calls elsewhere. Both lose their input lists and all spelling
// answers. A third reader can still locate the diagnostic and force a retry.
fn cut_short(tag: &str, flags: &[&str], second_reader: bool) -> (String, Value) {
    let header = "namespace legacy { struct fltSemantics; struct APFloat { static const legacy::fltSemantics &read(); }; }
namespace legacy { int myfunc(); }
using legacy::fltSemantics;
const fltSemantics *get();
";
    let reader = format!(
        "#include \"hook.h\"\n#define XX(x) (#x, x)\nstatic void more(){{\n{}}}\n",
        "XX(legacy::myfunc());\n".repeat(21)
    );
    let other = "namespace legacy { int myfunc(){return 0;} }
#define XX(x) (#x, x)
inline int useIt() { return XX(legacy::myfunc()); }
";
    compare(tag, &reader, other, "", Some(header), second_reader.then_some(&reader), flags)
}

#[test]
fn wp507_cut_short_without_ladders_verifies_the_restored_base() {
    for (tag, flags) in
        [("cut-short-plain", &[][..]), ("cut-short-judge", &["--judge-rounds", "4"])]
    {
        let (patch, summary) = cut_short(tag, flags, true);
        let [trial, restored] = rounds_of(&summary) else { panic!("{summary:?}") };
        assert_eq!(get_str(trial, "stop_reason"), Some("continue"));
        let trial_gate = trial.get("publication").unwrap();
        assert_eq!(trial_gate.get("checked"), Some(&Value::Bool(true)));
        assert_eq!(rows(trial_gate, "rejected").len(), 3);
        let gate = restored.get("publication").unwrap();
        assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
        assert!(rows(gate, "missing").is_empty());
        assert!(rows(gate, "rejected").is_empty());
        assert_ne!(gate.get("verify_round"), trial_gate.get("verify_round"));
        assert_eq!(get_str(restored, "stop_reason"), Some("base_verified"));
        assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
        assert!(get_str(&summary, "overlay").is_some());
        assert!(rows(&summary, "changed_files").is_empty());
        assert!(patch.is_empty(), "{patch}");
        let sides = summary.get("sides").unwrap();
        assert!(rows(sides, "movers").is_empty());
        assert_eq!(rows(sides, "stayers").len(), 4);
        assert!(!patch.contains("static const acme::fltSemantics &read()"), "{patch}");
        assert!(!patch.contains("+using acme::fltSemantics;"), "{patch}");
    }
}

#[test]
fn wp507_deferred_reader_count_is_independent_of_the_number_of_spellings() {
    let (_, summary) = cut_short("cut-short-single", LADDERS, false);
    let [first, last] = rows(&rounds_of(&summary)[0], "judge_passes") else {
        panic!("{summary:?}")
    };
    assert_eq!(get_u64(first, "deferred_spellings"), Some(2));
    assert_eq!(get_u64(first, "deferred_spelling_readers"), Some(1));
    assert_eq!(get_u64(last, "deferred_spellings"), Some(0));
    assert_eq!(get_u64(last, "deferred_spelling_readers"), Some(0));
}

#[test]
fn wp507_cut_short_readers_blind_ordinary_spellings_until_repaired() {
    let (patch, summary) = cut_short("cut-short", LADDERS, true);
    published(&patch, &summary, 3, 1);
    let round = &rounds_of(&summary)[0];
    let [first, last] = rows(round, "judge_passes") else { panic!("{round:?}") };
    // Two obligations in the same header, read by the same two readers.
    // Count the readers once, even if both images list them.
    for (pass, count) in [(first, 2), (last, 0)] {
        assert_eq!(get_u64(pass, "deferred_spellings"), Some(count));
        assert_eq!(get_u64(pass, "deferred_spelling_readers"), Some(count));
    }
    assert_eq!(get_u64(first, "m4.rq.judge.blinded"), Some(1));
    assert_eq!(get_u64(last, "m4.rq.judge.blinded"), Some(0));
    assert_eq!(last.get("overlay"), summary.get("overlay"));
    assert!(rows(&summary, "refutations").is_empty());
    let [pin] = rows(round.get("site_ladders").unwrap(), "pins") else { panic!("{round:?}") };
    assert_eq!(get_str(pin, "reason"), Some("diagnostic"));
    assert!(patch.contains("static const acme::fltSemantics &read()"), "{patch}");
    assert!(patch.contains("+using acme::fltSemantics;"), "{patch}");
}

// These are the complete-worker controls for wp477_worker_loss. Keep the
// three original inputs but use the shipping binary for unchanged answers.
#[test]
fn wp507_merge_control_with_complete_cross_reader_evidence() {
    let (patch, summary) =
        compare("merge-control", HOOK, "int user2(){return 2;}\n", DEP, None, Some(INCLUDE), &[]);
    published(&patch, &summary, 1, 1);
    assert!(!patch.contains("+namespace acme { int hook"), "{patch}");
    let gate = rounds_of(&summary).last().unwrap().get("publication").unwrap();
    assert!(rows(gate, "missing").is_empty());
}

#[test]
fn wp507_pending_controls_carry_the_matching_group_for_both_drivers() {
    for (tag, flags) in [
        ("pending-control", &[][..]),
        ("ladder-pending", &["--site-ladders", "--judge-rounds", "1"]),
    ] {
        let (patch, summary) = compare(
            tag,
            HOOK,
            "int user2(){return 2;}\n",
            "#ifndef Y_H\n#include \"missing.h\"\n#endif\n",
            None,
            Some("#define Y_H 1\n#include \"dep/d.h\"\n"),
            flags,
        );
        let gate = rounds_of(&summary).last().unwrap().get("publication").unwrap();
        assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
        assert!(rows(gate, "missing").is_empty());
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        let [entry] = rows(&summary, "carried_pending") else { panic!("{summary:?}") };
        assert_eq!(entry.get("observer"), unit(&summary, "/c.cpp").get("observer"));
        assert_eq!(
            rows(entry, "causes"),
            [Value::Str("unsupported ownership/skipped-group-reads-owned-macro".into(),)]
        );
        assert!(rows(&summary, "refutations").is_empty());
        assert!(patch.contains("+namespace acme { int spare"), "{patch}");
    }
}
