//! Published bytes and the owned partition must describe the same move.
use super::wp438_judge::run_with_options;
use super::wp571_split::with_one_pass;
use super::*;

pub(super) fn check(summary: &Value, moved: u64, stayed: u64, pct: f64, causes: &[(&str, u64)]) {
    let census = summary.get("stayer_census").unwrap();
    let sides = summary.get("sides").unwrap();
    let [round] = summary.get("rounds").unwrap().as_array().unwrap() else { panic!() };
    for (key, expected) in [("movers", moved), ("stayers", stayed)] {
        assert_eq!(get_u64(census, key), Some(expected), "{census:?}");
        assert_eq!(get_u64(round, key), Some(expected), "{census:?}");
        let side = sides.get(key).unwrap().as_array().unwrap();
        assert_eq!(side.len() as u64, expected, "{sides:?}");
    }
    let movers = sides.get("movers").unwrap().as_array().unwrap();
    let stayers = sides.get("stayers").unwrap().as_array().unwrap();
    assert!(movers.iter().all(|m| !stayers.contains(m)));
    assert_eq!(census.get("moved_pct"), Some(&Value::Float(pct)), "{census:?}");
    for &(cause, count) in causes {
        assert_eq!(get_u64(census.get("by_rule").unwrap(), cause), Some(count), "{census:?}");
    }
}

#[test]
fn wp495_refusal_keeps_y_even_with_an_independent_winner() {
    let root = test_root("wp495-refusal");
    let source = "namespace legacy{int x,y;} namespace legacy{int z;}\n";
    let summary =
        run_with_options(&root, "10", source, "stay legacy::x\n", &[], &["--site-ladders"]);
    check(&summary, 1, 2, 33.3, &[("S3:policy", 1), ("-:stay_not_honoured", 1)]);
    assert_eq!(
        fs::read_to_string(root.join("final.patch")).unwrap(),
        format!(
            "--- m.cpp\n+++ m.cpp\n@@ -1 +1 @@\n-{source}+namespace legacy{{int x,y;}} namespace acme{{int z;}}\n"
        )
    );
}

#[test]
fn wp495_cross_reader_keeps_next_and_moves_only_spare() {
    let root = test_root("wp495-cross-reader");
    let header = r"namespace legacy { template<class T> struct A {}; }
namespace legacy { template<class T> struct A<T*> {}; }
namespace legacy {
#ifndef SECOND
template<> struct A<int*> {};
#else
inline int next() { return 3; }
#endif
}
namespace legacy { inline int spare() { return 42; } }
namespace legacy {
template<class T> int pick(T t) { return int(t); }
inline int pick(int t) { return t; }
}
template<class T> int call(T t) { return legacy::pick(t); }
";
    let main = "#include \"t.h\"\n#define DISCARD_PASTE(...)\n#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) sizeof(x))\nint main() { return XX(legacy::A<char>); }\n";
    let second = "#define SECOND\n#include \"t.h\"\nint ok() { return legacy::spare(); }\nint use() { return legacy::next(); }\n";
    let summary = run_with_options(
        &root,
        "10",
        main,
        "stay legacy::A\nstay legacy::pick\n",
        &[("t.h", header), ("b.cpp", second)],
        &["--site-ladders"],
    );
    check(&summary, 1, 6, 14.3, &[("S3:policy", 5), ("-:stay_not_honoured", 1)]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { inline int spare()"), "{patch}");
    let stay = fs::read_to_string(root.join("store/stay-explain.1")).unwrap();
    let opening = header.find("namespace legacy {\n#ifndef").unwrap();
    assert!(
        stay.lines().any(|line| {
            line.starts_with("-\tstay_not_honoured\tlegacy::next()\t")
                && line.ends_with(&format!("/t.h@{opening}"))
        }),
        "{stay}"
    );
    assert!(patch.contains(" int use() { return legacy::next(); }"), "{patch}");
    assert!(!patch.contains("acme::next"), "{patch}");
}

const PARTIAL: &str =
    "namespace legacy{extern int x,y;} namespace legacy{int y;} namespace legacy{int z;}\n";
const TIED: &str =
    "namespace legacy{extern int x,y;} namespace legacy{int y,z;} namespace legacy{int spare;}\n";
const BOTH: &str = "namespace legacy{extern int x,y,w;} namespace legacy{inline int y; inline int w;} namespace legacy{inline int z;}\n";
const MAIN: &str = "int main() { return 3; }\n";

#[test]
fn wp495_a_moved_definition_cannot_cover_a_held_declaration() {
    let image = PARTIAL.trim_end().replace("legacy{int z", "acme{int z");
    let extra = [("main.cpp", MAIN)];
    let end = (&[&image[..]][..], [1, 2], 3);
    with_one_pass("wp495-partial", PARTIAL, &extra, "stay legacy::x\n", &["legacy::y"], end);
}

#[test]
fn wp495_a_moved_definition_cannot_cover_a_held_declaration_with_two_passes() {
    let root = test_root("wp495-partial");
    let summary = run_with_options(&root, "10", PARTIAL, "stay legacy::x\n", &[], REPAIR);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let round = &summary.get("rounds").unwrap().as_array().unwrap()[0];
    let gate = round.get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(gate.get("rejected").unwrap().as_array().unwrap().is_empty());
    assert_eq!(
        gate.get("verify_round"),
        wp463_ladders::rows(wp463_ladders::report(&summary), "blame")
            .last()
            .unwrap()
            .get("verify_round")
    );
    check(&summary, 1, 2, 33.3, &[("S3:policy", 1), ("S6:pin", 1)]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        patch.contains(
            "+namespace legacy{extern int x,y;} namespace legacy{int y;} namespace acme{int z;}"
        ),
        "{patch}"
    );
    assert_split_diagnosis(&summary, 1);
}

/// The ladders with two passes, where a judgment finds that an opening of a
/// mover is not written. With one pass the mover stays before it (WP-726).
const REPAIR: &[&str] = &["--site-ladders", "--passes", "2"];

fn assert_split_diagnosis(summary: &Value, n: u64) {
    use super::wp463_ladders::{report, rows};
    let ladder = report(summary);
    let [first, second, last] = rows(ladder, "blame") else { panic!("{ladder:?}") };
    assert_eq!(get_u64(first, "units_refuted"), Some(0));
    assert_eq!(get_u64(second, "units_refuted"), Some(n));
    assert!(rows(last, "refutations").is_empty());
    let pins = rows(ladder, "pins");
    assert_eq!(pins.len() as u64, n);
    for pin in pins {
        assert_eq!(get_str(pin, "reason"), Some("diagnostic"));
        assert_eq!(get_str(pin, "repair"), Some("hard_pin"));
        assert_eq!(pin.get("target"), pin.get("key"));
        assert!(pin.get("key").is_some());
        assert_eq!(pin.get("verify_round"), second.get("verify_round"));
    }
    for round in [first, second] {
        assert_eq!(get_u64(round, "sites_refuted"), Some(n));
        for r in rows(round, "refutations") {
            assert_eq!(get_str(r, "reason"), Some("diagnostic"));
            assert_eq!(get_str(r, "blame"), Some("edited"));
            let target = r.get("target").unwrap();
            let history = rows(ladder, "sites")
                .iter()
                .find(|s| {
                    s.get("path") == target.get("path")
                        && s.get("lo") == target.get("lo")
                        && s.get("hi") == target.get("hi")
                })
                .unwrap();
            let [one, two] = rows(history, "refutations") else { panic!("{history:?}") };
            assert_eq!(get_u64(one, "rung"), Some(1));
            assert_eq!(get_u64(two, "rung"), Some(2));
        }
    }
}

#[test]
fn wp502_split_declarator_holds_an_indivisible_neighbour_only() {
    let image = TIED.trim_end().replace("legacy{int spare", "acme{int spare");
    let extra = [("main.cpp", MAIN)];
    let end = (&[&image[..]][..], [1, 3], 3);
    with_one_pass("wp502-tied", TIED, &extra, "stay legacy::x\n", &["legacy::y"], end);
}

#[test]
fn wp502_split_declarator_holds_an_indivisible_neighbour_only_with_two_passes() {
    let root = test_root("wp502-tied");
    let summary = run_with_options(&root, "5", TIED, "stay legacy::x\n", &[], REPAIR);
    check(&summary, 1, 3, 25.0, &[("S3:policy", 1), ("S6:pin", 1), ("-:stay_not_honoured", 1)]);
    assert_split_diagnosis(&summary, 1);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace legacy{extern int x,y;} namespace legacy{int y,z;} namespace acme{int spare;}"),"{patch}");
}

#[test]
fn wp502_two_split_declarators_in_both_observer_orders() {
    let image = BOTH.trim_end().replace("legacy{inline int z", "acme{inline int z");
    let include = "#include \"api.h\"\n";
    for (order, files) in [("first", ["a.cpp", "main.cpp"]), ("last", ["main.cpp", "z.cpp"])] {
        let text = |file| if file == "main.cpp" { MAIN } else { include };
        let extra = [("api.h", BOTH), (files[0], text(files[0])), (files[1], text(files[1]))];
        let end = (&[&image[..]][..], [1, 3], 3);
        let stay = ["legacy::w", "legacy::y"];
        let tag = format!("wp502-both-{order}");
        with_one_pass(&tag, include, &extra, "stay legacy::x\n", &stay, end);
    }
}

#[test]
fn wp502_two_split_declarators_in_both_observer_orders_with_two_passes() {
    let mut expected = None;
    for reverse in [false, true] {
        let root = test_root("wp502-both");
        let source = "#include \"api.h\"\n";
        let summary = wp438_judge::run_configured(
            &root,
            "5",
            source,
            "stay legacy::x\n",
            &[("api.h", BOTH), ("b.cpp", source)],
            REPAIR,
            |db| {
                if reverse {
                    write_cdb(
                        db.parent().unwrap(),
                        oracle::oracle().as_command_word(),
                        &["b.cpp", "m.cpp"],
                    );
                }
            },
        );
        check(&summary, 1, 3, 25.0, &[("S3:policy", 1), ("S6:pin", 2)]);
        assert_split_diagnosis(&summary, 2);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains("+namespace legacy{extern int x,y,w;} namespace legacy{inline int y; inline int w;} namespace acme{inline int z;}"),"{patch}");
        let result = (patch, summary.get("sides").unwrap().clone());
        assert_eq!(&result, expected.get_or_insert_with(|| result.clone()));
    }
}

#[test]
fn wp495_wrap_and_file_scope_definition_move_the_same_unit_once() {
    let root = test_root("wp495-wrap");
    let source = "namespace legacy {\nint x;\nint f();\n}\nnamespace legacy {int f();}\nint legacy::f() {return 3;}\nint use(){return legacy::f();}\n";
    let summary =
        run_with_options(&root, "10", source, "stay legacy::x\n", &[], &["--site-ladders"]);
    check(&summary, 1, 1, 50.0, &[("S3:policy", 1)]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    for line in [
        "+} namespace legacy { int x; } namespace acme {",
        "+namespace acme {int f();}",
        "+int acme::f() {return 3;}",
        "+int use(){return acme::f();}",
    ] {
        assert!(patch.contains(line), "{patch}");
    }
}

#[test]
fn wp495_macro_name_moves_by_leading_cut() {
    let root = test_root("wp495-cut");
    let source = "#define L legacy\nnamespace L { int x; int z; }\n";
    let summary =
        run_with_options(&root, "10", source, "stay legacy::x\n", &[], &["--site-ladders"]);
    check(&summary, 1, 1, 50.0, &[("S3:policy", 1)]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace L { int x; } namespace acme { int z; }"), "{patch}");
}

#[test]
fn wp495_a_kept_declarator_can_follow_its_moved_class() {
    let root = test_root("wp495-using");
    let source = "namespace legacy { struct A {void f();}; }\nusing legacy::A;\nvoid A::f() {}\n";
    let summary = run_with_options(&root, "10", source, "", &[], &["--site-ladders"]);
    check(&summary, 1, 0, 100.0, &[]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        patch.contains("+namespace acme { struct A")
            && patch.contains("+using acme::A;\n void A::f() {}"),
        "{patch}"
    );
}

// The using-declaration can be outside the root in another namespace, or
// inside the root and move with it.
#[test]
fn wp557_declarator_through_a_using_declaration_counts_as_its_class() {
    for (name, source, moved, written) in [
        (
            "wp557-other",
            "namespace legacy { struct A {void f();}; }\nnamespace other { using legacy::A; }\nvoid other::A::f() {}\n",
            1,
            "+namespace other { using acme::A; }",
        ),
        (
            "wp557-inside",
            "namespace legacy { namespace w { struct A {void f();}; } using w::A; }\nusing namespace legacy;\nvoid A::f() {}\n",
            2,
            "+using namespace acme;",
        ),
    ] {
        let root = test_root(name);
        let summary = run_with_options(&root, "10", source, "", &[], &["--site-ladders"]);
        check(&summary, moved, 0, 100.0, &[]);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains(written), "{patch}");
    }
}

// Two classes A. The using-declaration names the one that stays.
#[test]
fn wp557_declarator_of_a_staying_class_is_a_stayer_beside_a_moving_namesake() {
    for (name, stays, moves) in
        [("wp557-stay", "legacy::A", "legacy::v::A"), ("wp557-stay-v", "legacy::v::A", "legacy::A")]
    {
        let root = test_root(name);
        let source = format!(
            "namespace legacy {{ struct A {{void f();}}; }}\nnamespace legacy {{ namespace v {{ struct A {{void f();}}; }} }}\nusing {stays};\nvoid A::f() {{}}\nvoid {moves}::f() {{}}\n"
        );
        let policy = format!("stay {stays}\n");
        let summary = run_with_options(&root, "10", &source, &policy, &[], &["--site-ladders"]);
        check(&summary, 1, 1, 50.0, &[("S3:policy", 1)]);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        let moved = moves.replace("legacy", "acme");
        assert!(patch.contains(&format!("+void {moved}::f() {{}}")), "{patch}");
        assert!(!patch.contains("-void A::f()") && !patch.contains("-using"), "{patch}");
    }
}

// S in sizeof(S) finds the forward declaration beside it. That one moves
// with the definition while f stays, so the use must name the new S.
#[test]
fn wp557_use_of_a_forward_declaration_follows_the_definition_away_from_a_stayer() {
    let root = test_root("wp557-forward");
    let source = "namespace legacy { struct S { char c[3]; }; }\nnamespace legacy { struct S; int f() { return sizeof(S); } }\nint main() { return legacy::f() - 3; }\n";
    let summary =
        run_with_options(&root, "10", source, "stay legacy::f\n", &[], &["--site-ladders"]);
    check(&summary, 1, 1, 50.0, &[("S3:policy", 1)]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        patch.contains("+namespace acme { struct S; } namespace legacy { int f() { return sizeof(::acme::S); } }"),
        "{patch}"
    );
}

#[test]
fn wp495_declaration_audit_requires_a_ladder_run_but_plain_audit_works_on_both() {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/mover_writes.py");
    for ladder in [false, true] {
        let root = test_root("wp495-audit");
        let options: &[&str] = if ladder { &["--site-ladders"] } else { &[] };
        run_with_options(&root, "10", "namespace legacy {int x;}\n", "", &[], options);
        for declarations in [false, true] {
            let mut cmd = proc::tool("python3");
            cmd.arg("-I").arg(&script).arg(root.join("summary.json")).arg("--slip").arg(slip_bin());
            if declarations {
                cmd.arg("--declarations");
            }
            let out = cmd.output().unwrap();
            let err = String::from_utf8(out.stderr).unwrap();
            if declarations && !ladder {
                assert!(!out.status.success() && out.stdout.is_empty());
                assert_eq!(err, "--declarations requires a ladder run (--site-ladders)\n");
            } else {
                assert!(out.status.success(), "{err}");
                let audit = json::parse(&out.stdout).unwrap();
                assert_eq!(get_u64(&audit, "movers"), Some(1));
                assert_eq!(get_u64(&audit, "no_write"), Some(0));
                if declarations {
                    assert_eq!(get_u64(&audit, "missing_readers"), Some(0));
                }
            }
        }
    }
}
