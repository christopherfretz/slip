//! WP-820. The ledger of a run: each hold with its origin, its plan, and
//! whether it cured what it answered (`spec/landed/migrate/WP-820.md`).
use super::wp463_ladders::rows;
use super::wp571_split::{OPEN, Run, USER as SPLIT_USER, migrate_limited};
use super::wp636_rejected_readers::{ALONE, chain};
use super::wp636_stays::{control, same_value};
use super::*;

const JUDGED: &[&str] = &["--judged-control", "--closed-world"];
const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

/// `m.cpp` uses `h` by the name of an alias, and nobody can respell that. Its
/// error names no unit.
const SHARED: &str = "#pragma once
namespace legacy { inline int h() { return 2; } }
namespace legacy { inline int spare() { return 4; } }
namespace legacy { struct Extra { int v; }; }
";
const USER: &str = "#include \"h.h\"
int p() { return legacy::spare() + legacy::Extra{5}.v; }
";
const NAMELESS: &str = "#include \"h.h\"
namespace L = legacy;
namespace legacy { int mine() { return 0; } }
int n(); int p();
int main() { return L::h() + legacy::mine() + n() + p(); }
";

fn run(
    tag: &str,
    standard: &str,
    main: &str,
    extra: &[(&str, &str)],
    more: &[&str],
    value: i32,
) -> Run {
    let tag = format!("wp820-{tag}-{standard}");
    let flags = [&*format!("-std={standard}")];
    let options = [JUDGED, more].concat();
    let run = migrate_limited("40", &flags, &tag, main, extra, "", &options);
    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
    same_value(standard, &run.root, &run.summary, value);
    run
}

fn nameless(tag: &str, standard: &str, more: &[&str]) -> Run {
    let extra = [("h.h", SHARED), ("n.cpp", ALONE), ("p.cpp", USER)];
    run(tag, standard, NAMELESS, &extra, more, 14)
}

fn chained(tag: &str, standard: &str, more: &[&str]) -> Run {
    let [dep, main] = chain(4);
    run(tag, standard, &main, &[("dep/dep.h", &dep), ("n.cpp", ALONE)], more, 4)
}

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    get_str(row, key).unwrap_or_else(|| panic!("no {key} in {row:?}"))
}

/// What a hold says, in short.
#[derive(Debug, Eq, PartialEq)]
struct Hold<'a> {
    plan: u64,
    /// After each judged plan.
    states: Vec<(u64, &'a str)>,
    keys: Vec<(&'a str, &'a str)>,
    /// The file name and the offset of each row, after its kind.
    origin: Vec<(&'a str, &'a str, u64)>,
}

fn holds(run: &Run) -> Vec<Hold<'_>> {
    let control = control(&run.summary);
    assert_eq!(get_u64(control, "rows_without_place"), Some(0), "{control:?}");
    let read = |hold| {
        let states: Vec<_> = rows(hold, "states")
            .iter()
            .map(|at| (get_u64(at, "plan").unwrap(), text(at, "state")))
            .collect();
        assert_eq!(text(hold, "state"), states.last().map_or("proposed", |at| at.1));
        assert_eq!(get_u64(hold, "returned"), Some(0), "{hold:?}");
        assert_eq!(hold.get("repeated"), Some(&Value::Bool(false)), "{hold:?}");
        let origin = rows(hold, "origin").iter().map(|row| {
            let file = text(row, "path").rsplit_once('/').unwrap().1;
            (text(row, "kind"), file, get_u64(row, "offset").unwrap())
        });
        Hold {
            plan: get_u64(hold, "plan").unwrap(),
            states,
            keys: rows(hold, "keys").iter().map(|k| (text(k, "name"), text(k, "why"))).collect(),
            origin: origin.collect(),
        }
    };
    rows(control, "holds").iter().map(read).collect()
}

/// The offset of `what` in `text`.
fn at(text: &str, what: &str) -> u64 {
    text.find(what).unwrap() as u64
}

/// Rules 1 to 3. The first hold answers a row and does not cure it. The second
/// answers the same row, and what it asks for does. The published image clears
/// the first one too.
#[test]
fn wp820_a_hold_that_cured_nothing_is_not_cleared_by_its_plan() {
    let error = ("diagnostic", "m.cpp", at(NAMELESS, "legacy;"));
    for standard in STANDARDS {
        let run = nameless("nameless", standard, &[]);
        let all = ["legacy::Extra", "legacy::h()", "legacy::spare()"];
        let want = [
            Hold {
                plan: 2,
                states: vec![(2, "not_cleared"), (3, "cleared")],
                keys: vec![("legacy::mine()", "file")],
                origin: vec![error],
            },
            Hold {
                plan: 3,
                states: vec![(3, "cleared")],
                keys: all.map(|name| (name, "inputs")).to_vec(),
                origin: vec![error],
            },
        ];
        assert_eq!(holds(&run), want, "{standard}");
        assert_eq!(run.side("movers").len(), 2, "{standard}");
        let new = ["+namespace acme { int solo() ", " struct Alone { int v; }; }"];
        assert!(new.iter().all(|text| run.patch.contains(text)), "{}", run.patch);
    }
}

/// Rules 2 and 3. Each stay makes the next function lose its name, so each step
/// has an origin of its own, and that is gone in the plan after it.
#[test]
fn wp820_each_step_of_a_chain_is_a_hold_with_its_own_origin() {
    let [dep, _] = chain(4);
    for standard in STANDARDS {
        let run = chained("chain", standard, &[]);
        // The place is where the read-only macro writes the name.
        let lost = ["only()\n", "f0()\n", "f1()\n", "f2()\n"];
        let names = ["legacy::f0()", "legacy::f1()", "legacy::f2()", "legacy::f3()"];
        let want = (2..).zip(names.iter().zip(lost)).map(|(plan, (name, lost))| Hold {
            plan,
            states: (plan..=5).map(|plan| (plan, "cleared")).collect(),
            keys: vec![(name, "diagnostic")],
            origin: vec![("diagnostic", "dep.h", at(&dep, lost))],
        });
        assert_eq!(holds(&run), want.collect::<Vec<_>>(), "{standard}");
    }
}

/// Rules 2 and 3 for a step before any judgment (WP-726): the origin is the
/// opening that is not written. `F` stays because of `f`, a friend of it.
#[test]
fn wp820_an_opening_that_is_not_written_is_an_origin() {
    let tied = "namespace legacy { struct F { friend void f(); }; }\n";
    for (name, tied, with) in [("opening", "", None), ("opening-tied", tied, Some("legacy::F"))] {
        let main = format!(
            "{OPEN}#define BOTH(N) OPEN {{ }} namespace N {{ void f() {{}} }}\nBOTH(legacy)\n{tied}"
        );
        for standard in STANDARDS {
            let run = run(name, standard, &main, &[("b.cpp", SPLIT_USER)], &[], 0);
            let want = Hold {
                plan: 2,
                states: vec![(2, "cleared")],
                keys: vec![("legacy::f()", "unwritten_opening:include_split")],
                origin: vec![("opening", "m.cpp", at(&main, "BOTH(legacy)"))],
            };
            assert_eq!(holds(&run), [want], "{name} {standard}");
            let control = control(&run.summary);
            assert_eq!(get_u64(control, "judgments"), Some(1));
            let [hold] = rows(control, "holds") else { panic!("{control:?}") };
            let edges: Vec<_> = rows(hold, "tied")
                .iter()
                .map(|t| (text(t, "name"), text(t, "from_name"), text(t, "edge")))
                .collect();
            let with: Vec<_> = with.iter().map(|&name| (name, "legacy::f()", "other")).collect();
            assert_eq!(edges, with, "{name} {standard}");
        }
    }
}

/// Rule 5. Neither the directory of the tree nor the number of workers changes
/// a word of the ledger.
#[test]
fn wp820_the_ledger_depends_on_neither_the_directory_nor_the_workers() {
    for (name, program) in
        [("nameless", nameless as fn(&str, &str, &[&str]) -> Run), ("chain", chained)]
    {
        let of = |tag: &str, more: &[&str]| {
            let run = program(&format!("same-{name}-{tag}"), "c++20", more);
            let control = control(&run.summary);
            let text = json::write_pretty(control.get("holds").unwrap()).unwrap();
            assert!(!rows(control, "holds").is_empty());
            let root = fs::canonicalize(&*run.root).unwrap();
            let same = text.replace(root.to_str().unwrap(), "ROOT");
            assert!(same.contains("\"ROOT/src/m.cpp\""), "{same}");
            same
        };
        let first = of("a", &["-j", "1"]);
        assert_eq!(of("b", &["-j", "1"]), first, "{name}: another directory");
        assert_eq!(of("c", &["-j", "4"]), first, "{name}: four workers");
    }
}
