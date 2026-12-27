//! WP-818 (`docs/wp/WP-818.md`), a trial. The judged control keeps the best
//! image that all readers accepted, and one step holds all that a rejected
//! reader reads if its rows name nothing.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::rows;
use super::wp636_stays::{causes, control, same_value, stays};
use super::wp702_apart::{CHAIN, CHAIN_POLICY, CHAIN_STAYS};
use super::*;

const JUDGED: [&str; 2] = ["--judged-control", "--closed-world"];

/// Two entities that only `n.cpp` reads.
const N: &str = "namespace legacy { int solo() { return 1; } struct Alone { int v; }; }
int n() { return legacy::solo() + legacy::Alone{2}.v; }
";

/// A namespace alias at a use, whose rejection names no entity.
const SILENT_H: &str = "#pragma once
namespace legacy { inline int h() { return 2; } }
namespace legacy { inline int spare() { return 4; } }
namespace legacy { struct Extra { int v; }; }
";
const SILENT_P: &str = "#include \"h.h\"
int p() { return legacy::spare() + legacy::Extra{5}.v; }
";
const SILENT_M: &str = "#include \"h.h\"
namespace L = legacy;
namespace legacy { int mine() { return 0; } }
int n(); int p();
int main() { return L::h() + legacy::mine() + n() + p(); }
";

/// How many entities move.
fn moved(summary: &Value) -> u64 {
    get_u64(get_field(summary, "stayer_census").unwrap(), "movers").unwrap()
}

/// `m.cpp` reads `h.h` and is rejected for the alias, and no row of it names an
/// entity. Its own file stayed first, and in a second step all that it reads.
/// With `wide` that is one step and one plan less, for the same image.
#[test]
fn wp818_a_reader_that_names_nothing_keeps_all_that_it_reads_in_one_step() {
    let files = [("h.h", SILENT_H), ("n.cpp", N), ("p.cpp", SILENT_P)];
    let why = "diagnostic: expected namespace name: all";
    let before = [
        format!("{why} of m.cpp: legacy::mine()"),
        format!("{why} that m.cpp reads: legacy::Extra; legacy::h(); legacy::spare()"),
    ];
    let wide = [format!(
        "{why} that m.cpp reads: legacy::Extra; legacy::h(); legacy::mine(); legacy::spare()"
    )];
    let [first, second] =
        [("", &before[..]), ("best,wide,print", &wide[..])].map(|(parts, stay)| {
            let root = test_root(&format!("wp818-silent-{}", stay.len()));
            let summary = with_trial_engine(parts, || {
                run_with_standard(&root, "40", SILENT_M, "", &files, &JUDGED, "c++20")
            });
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{parts}");
            assert_eq!(causes(&root, &summary), stay, "{parts}");
            let last = stays(&summary).pop().unwrap();
            assert_eq!(last.1, "inputs");
            assert_eq!(moved(&summary), 2, "{parts}");
            same_value("c++20", &root, &summary, 14);
            // One plan and one judgment for each stay, and the last.
            if !parts.is_empty() {
                let plans = rows(control(&summary), "plans");
                assert_eq!(plans.len(), 2, "{plans:?}");
                assert_eq!(get_u64(get_field(&plans[1], "holds").unwrap(), "inputs"), Some(4));
                assert!(
                    plans.iter().all(|plan| get_u64(plan, "judgments") == Some(1)),
                    "{plans:?}"
                );
            }
            fs::read_to_string(root.join("final.patch")).unwrap()
        });
    assert_eq!(first, second);
    assert!(first.contains("+namespace acme { int solo()") && !first.contains("h.h"), "{first}");
}

/// The fold cannot keep a class with a friend of the global namespace
/// (WP-686). So it refuses to hold all that `m.cpp` reads. The second set has
/// what `p.cpp` reads as well, which shares `h.h`, and not what `n.cpp` reads.
/// The class is in that one too, so the run ends, and nothing is published.
#[test]
fn wp818_a_wide_stay_that_the_fold_refuses_is_widened_once() {
    let header = format!(
        "{SILENT_H}struct Gl {{}};\nnamespace legacy {{ struct F {{ friend Gl; int a = 0; }}; }}\n"
    );
    let beside = format!("{SILENT_P}namespace legacy {{ int far() {{ return 7; }} }}\n");
    let files = [("h.h", &*header), ("n.cpp", N), ("p.cpp", &*beside)];
    let root = test_root("wp818-refused");
    let summary = with_trial_engine("best,wide,print", || {
        run_with_standard(&root, "40", SILENT_M, "", &files, &JUDGED, "c++20")
    });
    assert_eq!(get_str(&summary, "stop_reason"), Some("rejected"), "{summary:?}");
    assert!(stays(&summary).is_empty() && control(&summary).get("kept_image").is_none());
    let refused = control(&summary).get("refused_stay").unwrap();
    let mut held: Vec<_> = rows(refused, "units")
        .iter()
        .map(|unit| (get_str(unit, "name").unwrap(), get_str(unit, "reason").unwrap()))
        .collect();
    held.sort_unstable();
    let all = ["Extra", "F", "far()", "h()", "mine()", "spare()"].map(|n| format!("legacy::{n}"));
    assert_eq!(held, all.each_ref().map(|name| (&**name, "inputs")));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    assert_eq!((&*patch, moved(&summary)), ("", 0));
    same_value("c++20", &root, &summary, 14);
}

struct Chain {
    root: case_scratch::Scratch,
    summary: Value,
    patch: String,
}

impl Chain {
    fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }

    /// The image that was published in place of another end.
    fn kept(&self) -> Option<&Value> {
        control(&self.summary).get("kept_image")
    }
}

/// Four stays in a row, one more than three judgments can answer, beside two
/// entities that no rejected reader reads.
fn chain(tag: &str, budget: u64, parts: &str) -> Chain {
    let [library, header, main] = CHAIN;
    let main = main.replace("int main()", "int n();\nint main()");
    let main = main.replace("legacy::beside();", "legacy::beside() + n();");
    let files = [("dep/k.h", library), ("t.h", header), ("n.cpp", N)];
    let root = test_root(&format!("wp818-chain-{tag}"));
    let summary = with_trial_engine(parts, || {
        run_with_standard(&root, &budget.to_string(), &main, CHAIN_POLICY, &files, &JUDGED, "c++20")
    });
    same_value("c++20", &root, &summary, 45);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    Chain { root, summary, patch }
}

/// What is published moves both entities of `n.cpp`.
fn moves_the_rest(run: &Chain) -> bool {
    run.patch.contains("+namespace acme { int solo()") && run.patch.contains("struct Alone")
}

/// Whatever the budget is, what no rejected reader reads moves, once there is a
/// second judgment for it.
#[test]
fn wp818_a_chain_longer_than_the_budget_publishes_the_rest() {
    for budget in [1, 2, 3, 4, 40] {
        let run = chain(&format!("budget-{budget}"), budget, "best,wide");
        if budget == 1 {
            assert_eq!((run.stop(), &*run.patch), ("budget_exhausted", ""));
            assert_eq!(moved(&run.summary), 0);
            continue;
        }
        assert_eq!(run.stop(), "refusal_free", "{budget}");
        assert!(moves_the_rest(&run) && moved(&run.summary) >= 2, "{budget}: {}", run.patch);
        if budget == 40 {
            assert_eq!(causes(&run.root, &run.summary), CHAIN_STAYS);
            assert_eq!(moved(&run.summary), 3);
        }
    }
}

/// A plan without an image ends the run. With no accepted image before it,
/// nothing is published.
#[test]
fn wp818_an_end_before_any_accepted_image_publishes_nothing() {
    let run = chain("abandon", 40, "best,wide,abandon@3");
    assert_eq!((run.stop(), &*run.patch, moved(&run.summary)), ("pass_abandoned", "", 0));
    assert!(run.kept().is_none());
}

/// After an accepted image one more plan is made (`probe`), and it ends without
/// an image or without a judgment. The accepted one is published, to the byte.
#[test]
fn wp818_the_accepted_image_is_published_at_a_later_stop() {
    let whole = chain("whole", 40, "best,wide");
    assert!(whole.kept().is_none() && moves_the_rest(&whole));
    let probed = chain("probed", 40, "best,wide,print,probe");
    assert!(probed.kept().is_none());
    assert_eq!(probed.patch, whole.patch);
    let plans = rows(control(&probed.summary), "plans");
    let probe = get_u64(plans.last().unwrap(), "plan").unwrap();
    assert_eq!((probe, get_u64(plans.last().unwrap(), "best_moved")), (5, Some(3)));
    for (fault, stop) in [("abandon", "pass_abandoned"), ("budget", "budget_exhausted")] {
        let run = chain(fault, 40, &format!("best,wide,print,probe,{fault}@{probe}"));
        assert_eq!(run.patch, whole.patch, "{fault}");
        assert_eq!(run.stop(), "refusal_free", "{fault}");
        let kept = run.kept().unwrap_or_else(|| panic!("{:?}", run.summary));
        assert_eq!(get_str(kept, "stop"), Some(stop), "{fault}");
        assert_eq!((get_u64(kept, "plan"), get_u64(kept, "moved")), (Some(probe - 1), Some(3)));
        assert_eq!(moved(&run.summary), 3, "{fault}");
        let text = fs::read_to_string(run.root.join("stdout")).unwrap();
        let said =
            format!("stopped by {stop}: published the image of plan {}, 3 moved\n", probe - 1);
        assert!(text.contains(&said), "{text}");
        assert_eq!(causes(&run.root, &run.summary), CHAIN_STAYS, "{fault}");
    }
}
