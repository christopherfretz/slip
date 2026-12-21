//! WP-522. The generated calls to S0 and S1 become first diagnostics
//! one at a time. On the old schedule they consume both J4 and J5.
use super::wp438_judge::run_configured;
use super::wp463_ladders::{report, rows};
use super::*;

const MAIN: &str = "#define NAME\n#include \"def.h\"\nnamespace legacy { struct S0 {}; }\nnamespace legacy { struct S1 {}; }\n#include \"gen.inc\"\n";
const HEADER: &str =
    "namespace legacy { inline int Name(int){return 1;} }\nnamespace legacy { struct Other {}; }\n";
const READER: &str = "#include \"def.h\"\nusing namespace legacy;\nOther obj;\n";
// Qualified requests for T0 and T1 use independent alias trials.
// Unqualified requests would wait for the hard-pin turn alongside S0
// and S1, leaving only Name to isolate and no second half to protect.
const GENERATED: &str = r"#ifdef P0
static_assert(sizeof(legacy::T0)>0);
#endif
#ifdef P1
static_assert(sizeof(legacy::T1)>0);
#endif
#ifdef NAME
int v=legacy::Name(42);
namespace legacy { static_assert(sizeof(S0)>0); }
namespace legacy { static_assert(sizeof(S1)>0); }
#endif
";

fn run(root: &Path, reverse: bool, budget: &str) -> Value {
    let pin0 = "#define P0\nnamespace legacy { struct T0 {}; }\n#include \"gen.inc\"\n";
    let pin1 = "#define P1\nnamespace legacy { struct T1 {}; }\n#include \"gen.inc\"\n";
    run_configured(
        root,
        budget,
        MAIN,
        "",
        &[
            ("p0.cpp", pin0),
            ("p1.cpp", pin1),
            ("b.cpp", READER),
            ("def.h", HEADER),
            ("gen.inc", GENERATED),
        ],
        &[
            "--site-ladders",
            "--rebuilt",
            root.join("src/gen.inc").to_str().unwrap(),
            "--rounds-dir",
            root.join("rounds").to_str().unwrap(),
        ],
        |db| {
            if reverse {
                write_cdb(
                    db.parent().unwrap(),
                    oracle::oracle().as_command_word(),
                    &["b.cpp", "p1.cpp", "p0.cpp", "m.cpp"],
                );
            }
        },
    )
}

fn checkpoint(root: &Path, pass: &Value) -> Value {
    let round = get_u64(pass, "verify_round").unwrap();
    let path = root.join(format!("rounds/site-ladders-{round}.json"));
    json::parse(&fs::read(path).unwrap()).unwrap().get("site_ladders").unwrap().clone()
}

fn schedule(snapshot: &Value) -> Vec<(Vec<u64>, u64, u64, u64, &str)> {
    rows(snapshot, "pin_schedule")
        .iter()
        .map(|entry| {
            let ids = rows(entry, "elements")
                .iter()
                .map(|v| {
                    let Value::Int(id) = v else { panic!() };
                    u64::try_from(*id).unwrap()
                })
                .collect();
            (
                ids,
                get_u64(entry, "split_pass").unwrap(),
                get_u64(entry, "scheduled_pass").unwrap(),
                get_u64(entry, "latest_pass").unwrap(),
                get_str(entry, "reason").unwrap(),
            )
        })
        .collect()
}

#[test]
fn wp522_fresh_repairs_wait_for_both_halves() {
    let mut patches = Vec::new();
    for reverse in [false, true] {
        let root = test_root("wp522-fresh");
        // Allow all seven choices before reaching the reserve.
        let result = run(&root, reverse, "9");
        let ladder = report(&result);
        let passes = rows(ladder, "blame");
        assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
        assert_eq!(passes.len(), 7);
        assert_eq!(get_u64(&result, "pins_added"), Some(2));
        assert_eq!(get_u64(&result, "alias_count"), Some(3));
        assert!(rows(&result, "frozen_observers").is_empty());
        assert_eq!(rows(&passes[1], "newly_rejected").len(), 1);
        // WP-523 includes the Name alias in the second half. The first
        // half still lacks that name. WP-528 holds its dependent pair
        // until the alias returns. The first half loses one diagnostic.
        let alias = &rows(ladder, "elements")[2];
        assert_eq!(get_str(alias, "kind"), Some("old_spelling_alias"));
        assert_eq!(get_str(alias, "state"), Some("accepted"));
        let pair = &rows(ladder, "elements")[3];
        assert_eq!(get_str(pair, "kind"), Some("directive_pair"));
        assert_eq!(get_str(pair, "state"), Some("accepted"));
        assert_eq!(
            rows(ladder, "elements")
                .iter()
                .filter(|e| get_str(e, "kind") == Some("directive_pair"))
                .count(),
            1
        );
        assert_eq!(rows(pair, "birth_context"), [alias.get("id").unwrap().clone()]);
        for (i, name) in ["legacy::T0", "legacy::T1"].into_iter().enumerate() {
            let pass = &passes[i + 3];
            let ids: Vec<_> = rows(pass, "trial_elements")
                .iter()
                .map(|trial| get_u64(trial, "element").unwrap())
                .collect();
            assert_eq!(ids, if i == 0 { vec![0] } else { vec![1, 2, 3] });
            let trial = &rows(ladder, "elements")[i];
            assert_eq!(get_str(trial, "kind"), Some("old_spelling_alias"));
            assert_eq!(get_str(trial, "state"), Some("accepted"));
            assert_eq!(get_u64(trial, "reapplied"), Some(1));
            assert_eq!(
                get_u64(trial.get("origin").unwrap(), "lo"),
                Some(GENERATED.find(name).unwrap() as u64)
            );
            assert_eq!(rows(pass, "refutations").len(), [4, 2][i]);
            assert!(rows(pass, "context_missing").is_empty());
            assert!(rows(pass, "refutations").iter().all(|r| get_u64(
                r.get("target").unwrap(),
                "lo"
            ) != Some(
                GENERATED.find(name).unwrap() as u64
            )));
        }
        for (i, name) in ["S0", "S1"].into_iter().enumerate() {
            let pin = rows(ladder, "elements")
                .iter()
                .find(|e| {
                    get_u64(e.get("origin").unwrap(), "lo")
                        == Some(GENERATED.find(name).unwrap() as u64)
                })
                .unwrap();
            assert_eq!(get_str(pin, "kind"), Some("hard_pin"));
            assert_eq!(pin.get("verify_round"), passes[4 + i].get("verify_round"));
            assert_eq!(get_str(pin, "state"), Some("accepted"));
        }
        assert_eq!(
            schedule(&checkpoint(&root, &passes[1])),
            [(vec![0], 2, 4, 4, "split"), (vec![1, 2], 2, 5, 6, "split")]
        );
        assert_eq!(
            schedule(&checkpoint(&root, &passes[2])),
            [(vec![0], 2, 4, 4, "rollback"), (vec![1, 2], 2, 5, 6, "rollback")]
        );
        assert_eq!(
            schedule(&checkpoint(&root, &passes[3])),
            [(vec![1, 2], 2, 5, 6, "isolated_trial")]
        );
        assert!(checkpoint(&root, &passes[4]).get("pin_schedule").is_none());
        assert!(rows(passes.last().unwrap(), "refutations").is_empty());
        patches.push(fs::read(root.join("final.patch")).unwrap());
    }
    assert_eq!(patches[0], patches[1]);
}

#[test]
fn wp522_budget_stops_before_the_second_half() {
    let root = test_root("wp522-ceiling");
    // Four choices, then a terminal check and at most one withdrawal.
    let result = run(&root, false, "6");
    let ladder = report(&result);
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(4));
    let last = checkpoint(&root, &rows(ladder, "blame")[3]);
    assert_eq!(schedule(&last), [(vec![1, 2], 2, 5, 6, "judge_budget")]);
    assert_eq!(get_u64(&rows(&last, "elements")[1], "reapplied"), Some(0));
}

#[test]
fn wp523_single_alias_gets_its_own_retry_and_keeps_the_original_patch() {
    let root = test_root("wp522-no-split");
    let result = run_configured(
        &root,
        "8",
        "#define NAME\n#include \"def.h\"\n#include \"gen.inc\"\n",
        "",
        &[("b.cpp", READER), ("def.h", HEADER), ("gen.inc", "int v=legacy::Name(42);\n")],
        &[
            "--site-ladders",
            "--rebuilt",
            root.join("src/gen.inc").to_str().unwrap(),
            "--rounds-dir",
            root.join("rounds").to_str().unwrap(),
        ],
        |_| {},
    );
    let ladder = report(&result);
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(4));
    let passes = rows(ladder, "blame");
    assert_eq!(schedule(&checkpoint(&root, &passes[1])), [(vec![0], 2, 4, 4, "split")]);
    assert_eq!(schedule(&checkpoint(&root, &passes[2])), [(vec![0], 2, 4, 4, "rollback")]);
    assert!(checkpoint(&root, &passes[3]).get("pin_schedule").is_none());
    let patch = concat!(
        "--- b.cpp\n+++ b.cpp\n@@ -1,3 +1,3 @@\n #include \"def.h\"\n-using namespace legacy;\n",
        "+using namespace legacy; using namespace ::acme;\n Other obj;\n",
        "--- def.h\n+++ def.h\n@@ -1,2 +1,2 @@\n-namespace legacy { inline int Name(int){return 1;} }\n",
        "-namespace legacy { struct Other {}; }\n+namespace acme { inline int Name(int){return 1;} }  namespace legacy { using ::acme::Name; } \n",
        "+namespace acme { struct Other {}; }\n"
    );
    assert_eq!(fs::read(root.join("final.patch")).unwrap(), patch.as_bytes());
}

#[test]
fn wp523_isolated_retarget_reduces_alone_then_with_a_second_trial() {
    let root = test_root("wp523-retarget");
    let summary = run_configured(
        &root,
        "16",
        "#include \"def.h\"\n#include \"gen.inc\"\nnamespace legacy {int spare;}\n",
        "stay legacy::anchor\n",
        &[
            (
                "def.h",
                r"struct Base {}; struct Child : Base {};
namespace legacy { inline int anchor(){return 4;} }
#ifdef THIRD
namespace acme { constexpr int Name(Child){return 2;} }
#endif
namespace legacy { inline int Name(int){return 1;} }
",
            ),
            ("gen.inc", "int value=legacy::Name(42);\n"),
            (
                "third.cpp",
                r#"#define THIRD
#include "def.h"
using namespace legacy;
constexpr int Name(Base){return 1;}
constexpr int value2=Name(Child{});
static_assert(value2==1);
"#,
            ),
            (
                "dir.h",
                "namespace legacy { inline int moving(){return 4;} }\nusing namespace legacy;\n",
            ),
            ("d.cpp", "#include \"dir.h\"\nint x(){return moving();}\n"),
            ("e.cpp", "#include \"dir.h\"\nint b(){return moving();}\n"),
            (
                "f.cpp",
                "namespace acme { int resident; }\n#include \"dir.h\"\nint c(){return moving();}\n",
            ),
        ],
        &[
            "--site-ladders",
            "--rebuilt",
            root.join("src/gen.inc").to_str().unwrap(),
            "--rounds-dir",
            root.join("rounds").to_str().unwrap(),
        ],
        |_| {},
    );
    let passes = rows(report(&summary), "blame");
    let accepted = checkpoint(&root, &passes[3]);
    let retarget = &rows(&accepted, "elements")[0];
    assert_eq!(get_str(retarget, "kind"), Some("directive_retarget"));
    assert_eq!(get_str(retarget, "state"), Some("accepted"));
    let solo = passes[3].get("isolation").unwrap();
    assert_eq!(rows(solo, "elements"), [Value::Int(0)]);
    assert_eq!(get_str(solo, "stage"), Some("accepted"));
    let following = passes[4].get("isolation").unwrap();
    assert_eq!(rows(following, "elements"), [Value::Int(1)]);
    assert_eq!(following.get("control_overlay"), passes[3].get("overlay"));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+using namespace ::acme;"), "{patch}");
}
