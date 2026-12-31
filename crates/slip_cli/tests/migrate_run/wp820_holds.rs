//! WP-820. The ledger of a run: each hold with its origin, its plan, and
//! whether it cured what it answered (`spec/landed/migrate/WP-820.md`).
use super::one_pass::by_digest;
use super::wp463_ladders::rows;
use super::wp571_split::{OPEN, Run, USER as SPLIT_USER, listed_first, migrate_limited};
use super::wp636_rejected_readers::{ALONE, chain};
use super::wp636_stays::{control, kept_by_the_ledger, same_value};
use super::*;

const JUDGED: &[&str] = &["--judged-control"];
const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

/// Read-only, so nobody can respell what it expands to. `legacy` is declared in
/// each plan, so the error is at the name after it in each.
const CALL: (&str, &str) =
    ("dep/call.h", "#pragma once\nnamespace legacy {}\n#define CALL(F) legacy::F()\n");

/// The same for `h`, without parameters: no mark says where it is used, so an
/// error in it has no place (WP-898).
const BARE: (&str, &str) =
    ("dep/call.h", "#pragma once\nnamespace legacy {}\n#define CALL_H legacy::h()\n");

/// `m.cpp` uses `h` by the text of a read-only macro. Its error names no unit.
const SHARED: &str = "#pragma once
namespace legacy { inline int h() { return 2; } }
namespace legacy { inline int spare() { return 4; } }
namespace legacy { struct Extra { int v; }; }
";
const USER: &str = "#include \"h.h\"
int p() { return legacy::spare() + legacy::Extra{5}.v; }
";
const NAMELESS: &str = "#include \"h.h\"
#include \"dep/call.h\"
namespace legacy { int mine() { return 0; } }
int n(); int p();
int main() { return CALL(h) + legacy::mine() + n() + p(); }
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
    let extra = [CALL, ("h.h", SHARED), ("n.cpp", ALONE), ("p.cpp", USER)];
    run(tag, standard, NAMELESS, &extra, more, 14)
}

/// The same program with the macro without parameters.
fn bare(tag: &str, standard: &str) -> Run {
    let extra = [BARE, ("h.h", SHARED), ("n.cpp", ALONE), ("p.cpp", USER)];
    run(tag, standard, &NAMELESS.replace("CALL(h)", "CALL_H"), &extra, &[], 14)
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

/// For each hold its plan, and the state after each judged plan.
pub(super) fn states(summary: &Value) -> Vec<(u64, Vec<(u64, &str)>)> {
    let states = |hold| {
        let states = rows(hold, "states").iter();
        states.map(|at| (get_u64(at, "plan").unwrap(), text(at, "state"))).collect()
    };
    let holds = rows(control(summary), "holds").iter();
    holds.map(|hold| (get_u64(hold, "plan").unwrap(), states(hold))).collect()
}

/// The main file, the kind and the kind of the finding of each row that this
/// hold answers.
pub(super) fn origin(hold: &Value) -> Vec<(&str, &str, Option<&str>)> {
    let rows = rows(hold, "origin").iter();
    let main = |row| text(row, "reader").rsplit_once('/').unwrap().1;
    rows.map(|row| (main(row), text(row, "kind"), get_str(row, "finding"))).collect()
}

/// The offset of `what` in `text`.
fn at(text: &str, what: &str) -> u64 {
    text.find(what).unwrap() as u64
}

/// Rules 1 to 3. The first hold answers a row and does not cure it. The second
/// answers the same row, and what it asks for does. The published image clears
/// the first one too. If the error is at an invocation, the first hold is for the
/// name there and cures it (WP-898).
#[test]
fn wp820_a_hold_that_cured_nothing_is_not_cleared_by_its_plan() {
    let _back_out = back_out::back_out();
    let error = ("diagnostic", "m.cpp", at(NAMELESS, "h) +"));
    for standard in STANDARDS {
        let run = nameless("nameless", standard, &[]);
        let want = [Hold {
            plan: 2,
            states: vec![(2, "cleared")],
            keys: vec![("legacy::h()", "refuted_name")],
            origin: vec![error],
        }];
        assert_eq!(holds(&run), want, "{standard}");
        assert_eq!(run.side("movers").len(), 5, "{standard}");
    }
    let error = ("diagnostic", "call.h", at(BARE.1, "h()"));
    for standard in STANDARDS {
        let run = bare("nameless-bare", standard);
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

/// The census names the first hold that keeps each entity. No entity is counted
/// twice. For the invocation it is the hold for the name (WP-898).
#[test]
fn wp820_the_census_says_which_hold_keeps_an_entity() {
    let _back_out = back_out::back_out();
    for standard in STANDARDS {
        let run = nameless("census", standard, &[]);
        kept_by_the_ledger(&run.summary, &[]);
        let census = get_field(&run.summary, "stayer_census").unwrap();
        let [row] = rows(census, "rows") else { panic!("{census:?}") };
        assert_eq!([text(row, "name"), text(row, "cause")], ["legacy::h()", "hold:refuted_name"]);

        let run = bare("census-bare", standard);
        kept_by_the_ledger(&run.summary, &[]);
        let census = get_field(&run.summary, "stayer_census").unwrap();
        let mut causes: Vec<_> = rows(census, "rows")
            .iter()
            .map(|row| (text(row, "name"), text(row, "cause")))
            .collect();
        causes.sort_unstable();
        let want = [
            ("legacy::Extra", "hold:inputs"),
            ("legacy::h()", "hold:inputs"),
            ("legacy::mine()", "hold:file"),
            ("legacy::spare()", "hold:inputs"),
        ];
        assert_eq!(causes, want, "{standard}");
        let classes = get_field(census, "pinned_by_class").unwrap();
        let count = |class| get_u64(classes, class);
        assert_eq!([count("hold:file"), count("hold:inputs")], [Some(1), Some(3)]);
        assert_eq!(run.side("movers").len(), 2, "{standard}");
    }
}

/// `spec/landed/harness/WP-820.md`, the census. The row of a tied entity keeps the
/// rule that the fold gives it, so its cause is in no class of `pinned_by_class`.
#[test]
fn wp820_a_tie_cause_is_in_no_class() {
    let _judge = by_digest();
    let tied = "struct Gl {};\n\
                namespace legacy { struct F { friend Gl; friend void f(); }; }\n";
    let main = format!(
        "{OPEN}#define BOTH(N) OPEN {{ }} namespace N {{ void f() {{}} }}\nBOTH(legacy)\n{tied}"
    );
    let extra = [("b.cpp", SPLIT_USER)];
    let options = ["--judged-control"];
    let tag = "wp820-tie-class";
    let (first, lines) = listed_first("c++20", tag, &main, &extra, "", &options, &["legacy::f()"]);
    let run = migrate_limited("5", &["-std=c++20"], tag, &main, &extra, &lines, &options);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    same_value("c++20", &run.root, &run.summary, 0);
    let census = get_field(&first, "stayer_census").unwrap();
    let counts = |field| {
        let counts = get_field(census, field).unwrap().as_object().unwrap().iter();
        counts.map(|(name, n)| (name.as_str(), n.as_u64().unwrap())).collect::<Vec<_>>()
    };
    assert_eq!(counts("by_rule"), [("S6:pin", 1), ("S7:dependent_to_primary", 1)]);
    assert_eq!(counts("pinned_by_class"), [("hold:unwritten_opening:include_split", 1)]);
    assert_eq!(get_u64(census, "followers"), Some(1));
    let friend = rows(census, "rows").iter().find(|row| text(row, "name") == "legacy::F").unwrap();
    assert_eq!(text(friend, "rule"), "S7:dependent_to_primary");
    assert_eq!(text(friend, "cause"), "hold:tie:other");
}

/// Rules 2 and 3. Each stay makes the next function lose its name, so each step
/// has an origin of its own, and that is gone in the plan after it.
#[test]
fn wp820_each_step_of_a_chain_is_a_hold_with_its_own_origin() {
    let _back_out = back_out::back_out();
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
/// opening that is not written. `F` stays because of `f`, a friend of it. Only with
/// `--back-out` is that image published (WP-980).
#[test]
fn wp820_an_opening_that_is_not_written_is_an_origin() {
    let _back_out = back_out::back_out();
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
    let _back_out = back_out::back_out();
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

/// The ties of the first hold of a run in the directory `tag`.
fn tied(tag: &str, standard: &str) -> Vec<[String; 3]> {
    let k = "#define PAIR(N) namespace legacy { static int N##h() { return 2; } \
             static int N##spare() { return 4; } }\n";
    let main = "#include \"h.h\"
#include \"dep/call.h\"
namespace legacy { int mine() { return 0; } }
int n(); int p();
int main() { return CALL(ah) + legacy::mine() + n() + p(); }
";
    let extra = [
        CALL,
        ("k.h", k),
        ("h.h", "#pragma once\n#include \"k.h\"\nPAIR(a)\n"),
        (
            "n.cpp",
            "#include \"k.h\"\nPAIR(b)\nint n() { return legacy::bh() + legacy::bspare(); }\n",
        ),
        ("p.cpp", "#include \"h.h\"\nint p() { return legacy::aspare(); }\n"),
    ];
    let flags = [&*format!("-std={standard}")];
    let run = migrate_limited("40", &flags, tag, main, &extra, "", JUDGED);
    same_value(standard, &run.root, &run.summary, 12);
    let holds = rows(control(&run.summary), "holds");
    let words = |tie| ["name", "from_name", "edge"].map(|key| text(tie, key).to_owned());
    holds.iter().flat_map(|hold| rows(hold, "tied")).map(words).collect()
}

/// Rules 2 and 5. The functions of `h.h` are asked for, and those of `n.cpp`
/// are written by the same macro text. The names in `n.cpp` and `p.cpp` get
/// their paths (WP-896), so only `m.cpp` is left to answer. All are local to a file, so their keys
/// have the directory in them, and each directory puts them in another order.
#[test]
fn wp820_the_ties_of_a_hold_do_not_depend_on_the_directory() {
    let _back_out = back_out::back_out();
    let want = ["legacy::bh()", "legacy::bspare()"]
        .map(|name| [name, "legacy::ah()", "shared_text"].map(str::to_owned));
    for n in 0..8 {
        let standard = STANDARDS[n % 3];
        assert_eq!(tied(&format!("wp820-tied-{n}"), standard), want, "{n} {standard}");
    }
}

/// `q.cpp` uses `h` by the text of a read-only macro. Its error names no unit,
/// and only the last hold answers it.
const OTHER: [(&str, &str); 3] = [
    CALL,
    ("h.h", "#pragma once\nnamespace legacy { inline int h() { return 2; } }\n"),
    ("q.cpp", "#include \"h.h\"\n#include \"dep/call.h\"\nint q() { return CALL(h); }\n"),
];

/// Rule 2. Two readers are rejected, and the step makes the unit stay that the
/// rows of `m.cpp` name or are around: an error, a finding, or a split. The
/// other reader is not in the origin. It has a hold of its own.
#[test]
fn wp820_the_origin_has_only_the_readers_whose_rows_led_to_the_step() {
    let _back_out = back_out::back_out();
    let only = "#pragma once
namespace legacy { constexpr int only() { return 1; } }
#define K() only()
#define C0() f0()
";
    let error = "#include \"dep/dep.h\"
namespace legacy { int f0() { return K(); } int f1() { return C0(); } }
int q();
int main() { return legacy::f1() + q(); }
";
    let size = "#pragma once
namespace legacy { struct B { char c[4]; }; }
namespace acme { struct B { char c[5]; }; }
#define SIZE() sizeof(B)
";
    let finding = "#include \"dep/dep.h\"
namespace legacy { int f() { return SIZE(); } int unrelated() { return 7; } }
int q();
int main() { return legacy::f() + legacy::unrelated() + q(); }
";
    // This finding has no site, and that before is at one that is not edited.
    let class = "#include \"dep/dep.h\"
namespace legacy { struct T { char c[SIZE()]; }; int unrelated() { return 7; } }
int q();
int main() { return sizeof(legacy::T) + legacy::unrelated() + q(); }
";
    // This one names `v`.
    let named = "#include \"dep/dep.h\"
namespace legacy { inline constexpr int v = SIZE(); int unrelated() { return 7; } }
int q();
int main() { return legacy::v + legacy::unrelated() + q(); }
";
    let split = "#define OPEN namespace legacy
namespace legacy { struct N { int n; }; template <class T> int hv(T) { return 9; } \
template <class T> int look(T t) { int (*p)(T) = &hv; return p(t); } }
#define BOTH(M) OPEN { int hv(N); } namespace M { int hv(N a) { return a.n; } }
BOTH(legacy)
int q();
int main() { return legacy::look(legacy::N{3}) - 3 + q(); }
";
    // No digest has the type of `a`, so the finding says nothing of what is
    // near it. Only the refuted binding does. After a `:` without a space the name
    // has no path to step to (WP-964).
    let dep = "namespace acme { struct Dep { int k() const { return 50; } }; }
struct Dep { int k() const { return 7; } };
";
    let binding = "#include \"dep/dep.h\"
namespace legacy { int h(int n) { int a[n]; a[0] = 0; return n<0?0:Dep().k() + a[0]; } }
int q();
int main() { return legacy::h(3) + q(); }
";
    let row = |kind, finding| ("m.cpp", kind, finding);
    let [error_row, split_row] = ["diagnostic", "split"].map(|kind| vec![row(kind, None)]);
    let changed = vec![row("finding", Some("Changed"))];
    let near = changed.clone();
    let both = vec![changed[0], row("finding", Some("DerivedChanged"))];
    let refuted = vec![row("binding", None), row("finding", Some("Indeterminate"))];
    let programs = [
        ("error", only, error, ("legacy::f0()", "diagnostic"), error_row, 3),
        ("finding", size, finding, ("legacy::f()", "finding"), changed, 13),
        ("class", size, class, ("legacy::T", "finding"), near, 13),
        ("named", size, named, ("legacy::v", "finding"), both, 13),
        ("binding", dep, binding, ("legacy::h(int)", "finding"), refuted, 9),
        ("split", "", split, ("legacy::hv(legacy::N)", "split"), split_row, 8),
    ];
    for (name, dep, main, asked, origin_rows, value) in programs {
        let extra = [&OTHER[..], &[("dep/dep.h", dep)]].concat();
        for standard in STANDARDS {
            let tag = format!("wp820-origin-{name}-{standard}");
            let flags = [&*format!("-std={standard}")];
            let run = migrate_limited("40", &flags, &tag, main, &extra, "", JUDGED);
            same_value(standard, &run.root, &run.summary, value);
            let all = rows(control(&run.summary), "holds");
            let keys: Vec<_> =
                rows(&all[0], "keys").iter().map(|k| (text(k, "name"), text(k, "why"))).collect();
            assert_eq!(keys, [asked], "{tag}");
            assert_eq!(origin(&all[0]), origin_rows, "{tag}");
            let last = all.last().unwrap();
            assert_eq!(origin(last), [("q.cpp", "diagnostic", None)], "{tag}");
        }
    }
}

/// Rule 1. Verify does not accept `m.cpp`, whose array has no digest in either
/// image. Its findings have no place, so the key of each stands in for one. So with
/// `--records-only`; the compiler decides such a reader (WP-794 §2) and nothing stays.
#[test]
fn wp820_a_reader_that_verify_does_not_accept_has_its_findings_as_rows() {
    let _back_out = back_out::back_out();
    let main = "namespace legacy { inline int s() { return 7; } }
int k(int n) { int a[n]; a[0] = 0; return a[0]; }
int main() { return legacy::s() + k(1); }
";
    for standard in STANDARDS {
        let tag = format!("wp820-unverified-{standard}");
        let flags = [&*format!("-std={standard}")];
        let compared = format!("{tag}-compared");
        let run = migrate_limited("40", &flags, &compared, main, &[], "", JUDGED);
        assert!(run.patch.contains("namespace acme"), "{compared}: {}", run.patch);
        assert!(rows(control(&run.summary), "holds").is_empty(), "{compared}");
        same_value(standard, &run.root, &run.summary, 7);
        let run = migrate_limited(
            "40",
            &flags,
            &tag,
            main,
            &[],
            "",
            &[JUDGED, &["--records-only"]].concat(),
        );
        same_value(standard, &run.root, &run.summary, 7);
        let [hold] = rows(control(&run.summary), "holds") else { panic!("{:?}", run.summary) };
        let row = |finding| ("m.cpp", "unverified", Some(finding));
        assert_eq!(origin(hold), [row("DerivedIndeterminate"), row("Indeterminate")], "{tag}");
        for row in rows(hold, "origin") {
            assert!(get_str(row, "key").is_some(), "{tag}: {row:?}");
            assert_eq!(["path", "offset"].map(|key| row.get(key)), [Some(&Value::Null); 2]);
        }
        assert_eq!(get_u64(control(&run.summary), "rows_without_place"), Some(2), "{tag}");
    }
}

/// Rule 5. `m.cpp` has an error and `b.cpp` a finding, both only near `T`, and
/// in the second program both name `f`. The order of the two readers is another
/// one in each directory, and the reason of the hold is the same.
#[test]
fn wp820_an_error_and_a_finding_near_one_unit_give_one_reason() {
    let _back_out = back_out::back_out();
    let a = "#pragma once
namespace legacy { constexpr int only() { return 4; } }
#define SIZE() only()
";
    let b = "#pragma once
namespace legacy { struct B { char c[4]; }; }
namespace acme { struct B { char c[5]; }; }
#define SIZE() sizeof(B)
";
    let shared = "#pragma once
namespace legacy { namespace { struct T { char c[SIZE()]; }; } int unrelated(); }
";
    let main = "#include \"dep/a.h\"
#include \"f.h\"
int b();
namespace legacy { int unrelated() { return 7; } }
int main() { return sizeof(legacy::T) + legacy::unrelated() + b(); }
";
    let user = "#include \"dep/b.h\"\n#include \"f.h\"\nint b() { return sizeof(legacy::T); }\n";
    let extra = [("dep/a.h", a), ("dep/b.h", b), ("f.h", shared), ("b.cpp", user)];
    for n in 0..8 {
        let standard = STANDARDS[n % 3];
        let run = run(&format!("reason-{n}"), standard, main, &extra, &[], 15);
        let hold = &rows(control(&run.summary), "holds")[0];
        let keys: Vec<_> =
            rows(hold, "keys").iter().map(|k| (text(k, "name"), text(k, "why"))).collect();
        assert_eq!(keys, [("legacy::(anonymous namespace)::T", "finding")], "{n} {standard}");
        let want = [("b.cpp", "finding", Some("Changed")), ("m.cpp", "diagnostic", None)];
        assert_eq!(origin(hold), want, "{n} {standard}");
    }

    let base = "#pragma once\nnamespace legacy { inline int f(int) { return 4; } }\n";
    let a = format!("{base}#define SIZE() 4\n#define CALL_F() f(1)\n");
    let b = format!(
        "{base}namespace legacy {{ struct B {{ char c[4]; }}; }}
namespace acme {{ struct B {{ char c[5]; }}; }}
#define SIZE() sizeof(B)
#define CALL_F() legacy::f(1)
"
    );
    let shared = "#pragma once
namespace legacy { inline int f(char *) { return SIZE(); } inline int g() { return CALL_F(); } }
";
    let main = "#include \"dep/a.h\"
#include \"f.h\"
int b();
int main() { return legacy::g() + legacy::f((char*)0) + b(); }
";
    let user = "#include \"dep/b.h\"\n#include \"f.h\"\nint b() { return legacy::f((char*)0); }\n";
    let extra = [("dep/a.h", &*a), ("dep/b.h", &*b), ("f.h", shared), ("b.cpp", user)];
    for n in 0..8 {
        let options = [JUDGED, &["-j", "1"]].concat();
        let tag = format!("wp820-named-{n}");
        let run = migrate_limited("40", &["-std=c++20"], &tag, main, &extra, "", &options);
        let hold = &rows(control(&run.summary), "holds")[0];
        let keys: Vec<_> =
            rows(hold, "keys").iter().map(|k| (text(k, "name"), text(k, "why"))).collect();
        assert_eq!(keys, [("legacy::f(char *)", "finding")], "{n}");
    }
}
