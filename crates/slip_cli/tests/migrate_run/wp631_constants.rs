//! `--allow-startup-constant <path>=<variable>`: a variable that the front end
//! finds constant does not count in the units of the path
//! (`spec/landed/migrate/WP-631.md` section 3).

use super::*;

/// A table in a class template, and its size. Every compiler makes both
/// constants: g++ 13.3 and 14.2 and clang 19.1 give 6 -> 6 at C++17, C++20 and
/// C++23.
const TABLE: &str = "#pragma once
namespace legacy{
struct Op{ int k; constexpr Op(int k):k(k){} };
template<class T> struct P{ static const Op Ops[]; static const decltype(sizeof(0)) NumOps; };
template<class T> const Op P<T>::Ops[]={1,2,3};
template<class T> const decltype(sizeof(0)) P<T>::NumOps=sizeof(Ops)/sizeof(Ops[0]);
struct E{};
}
";
const SIZE: Program = Program {
    header: "",
    units: &[
        ("own.h", TABLE),
        (
            "m.cpp",
            "#include \"own.h\"
int main(){ return legacy::P<int>::NumOps+legacy::P<legacy::E>::Ops[2].k; }
",
        ),
    ],
};
const OPS: &str = "--allow-startup-constant";

/// COUNTED TODAY: only the front end's fact says that these are constants, and
/// g++ does not follow that fact everywhere. WP-668 is to tell which constants
/// hold for every compiler. This test then fails: the unit has no finding, and
/// the acceptance is to leave the recipe of the slice in the same change.
#[test]
fn a_table_and_its_size_in_a_class_template_are_counted() {
    for standard in STANDARDS {
        for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
            let ran = Ran::new(&format!("table{mode}"), SIZE, standard, options);
            ran.assert_refused(ORDER);
            let row = ran.row(0);
            assert_eq!(get_field(row, "only_undeclared"), Some(&Value::Bool(true)));
            assert_eq!(get_u64(row, "ordinary"), Some(0));
            let expected = [
                "acme::P<acme::E>::Ops",
                "acme::P<int>::NumOps",
                "legacy::P<int>::NumOps",
                "legacy::P<legacy::E>::Ops",
            ];
            let variables = strs(row, "variables");
            assert!(expected.iter().all(|e| variables.iter().any(|v| v == e)), "{variables:?}");
            // One ready line for each.
            let main = ran.root.join("src/m.cpp");
            for name in ["Ops", "NumOps"] {
                let line = format!(": {OPS} {}=legacy::P::{name}\n", main.display());
                assert!(ran.stderr.contains(&line), "{}", ran.stderr);
            }
            assert!(!ran.stderr.contains("--allow-startup-order"), "{}", ran.stderr);
        }
    }
}

/// The stop reason is that of a run without the finding. The acceptance shows
/// in the unit's row and in the last line.
#[test]
fn a_named_constant_is_taken_out_of_its_unit() {
    let options = [OPS, "SRC/m.cpp=legacy::P::Ops", OPS, "SRC=acme::P::NumOps"];
    for standard in STANDARDS {
        for (mode, more) in [("", &[][..]), ("-ladders", LADDERS)] {
            let options = [more, &options].concat();
            let ran = Ran::new(&format!("named{mode}"), SIZE, standard, &options);
            ran.assert_published("accepted");
            assert_eq!(get_str(&ran.summary, "stop_reason"), Some("refusal_free"));
            assert_eq!(ran.findings(), ORDER);
            let row = ran.row(0);
            assert_eq!(strs(row, "accepted_constants"), ["legacy::P::Ops", "legacy::P::NumOps"]);
            let main = ran.root.join("src/m.cpp");
            assert_eq!(get_str(row, "accepted_by"), main.to_str());
            assert_eq!(get_u64(ran.gate(), "accepted_by_path"), Some(0));
            assert_eq!(get_u64(ran.gate(), "accepted_by_constant"), Some(1));
            assert_eq!(states(&ran), ["used", "used"]);
            let names = ["legacy::P::NumOps", "legacy::P::Ops"];
            assert_eq!(strs(ran.gate(), "accepted_constants"), names);
            let last = ran.stdout.lines().find(|l| l.contains("startup_order ")).unwrap();
            assert!(
                last.ends_with(
                    "startup_order 0 unproven 0 accepted 1 accepted_by_constant (2 named)"
                ),
                "{last}"
            );
            let line = format!(
                "start-up order accepted by {OPS} for legacy::P::Ops, legacy::P::NumOps: {}: ",
                main.display()
            );
            assert!(ran.stdout.contains(&line), "{}", ran.stdout);
        }
    }
}

/// What became of each option.
fn states(ran: &Ran) -> Vec<&str> {
    let Some(Value::Array(rows)) = get_field(ran.gate(), "constants") else { panic!() };
    rows.iter().map(|r| get_str(r, "state").unwrap()).collect()
}

/// `more` stands beside the table. The other variables that start in the unit
/// still make the finding, and it names only those.
#[test]
fn what_is_not_named_still_refuses() {
    const STARTS: &str = "#include \"own.h\"
#include \"dep/d.h\"
int a=next();
int main(){ return a+legacy::P<int>::NumOps+legacy::P<legacy::E>::Ops[2].k; }
";
    const BESIDE: Program =
        Program { header: CLASS, units: &[("own.h", TABLE), ("m.cpp", STARTS)] };
    for (named, other) in [("Ops", "NumOps"), ("NumOps", "Ops")] {
        let option = format!("SRC/m.cpp=legacy::P::{named}");
        let ran = Ran::new(&format!("one-{named}"), BESIDE, "c++20", &[OPS, &option]);
        ran.assert_refused(ORDER);
        let row = ran.row(0);
        assert_eq!(strs(row, "accepted_constants"), [format!("legacy::P::{named}")]);
        let variables = strs(row, "variables");
        assert!(variables.iter().all(|v| v.ends_with(&format!("::{other}"))), "{variables:?}");
        assert_eq!(get_field(row, "accepted_by"), Some(&Value::Null));
        assert!(ran.stderr.contains(&format!("=legacy::P::{other}\n")), "{}", ran.stderr);
        assert!(!ran.stderr.contains(&format!("=legacy::P::{named}\n")), "{}", ran.stderr);
        assert_eq!(states(&ran), ["used"]);
    }
    // The path option takes the rest, and is counted by itself.
    let options = [OPS, "SRC=legacy::P::Ops", "--allow-startup-order", "SRC"];
    let ran = Ran::new("both-kinds", BESIDE, "c++20", &options);
    ran.assert_published("accepted");
    assert_eq!(get_u64(ran.gate(), "accepted_by_path"), Some(1));
    assert_eq!(get_u64(ran.gate(), "accepted_by_constant"), Some(0));
    assert_eq!(strs(ran.gate(), "accepted_constants"), [""; 0]);
    assert_eq!(strs(ran.row(0), "accepted_constants"), ["legacy::P::Ops"]);
}

/// The unit of [`CLASS_ASKED`], whose values change, with the table beside it.
#[test]
fn a_changed_order_still_refuses() {
    const CHANGED: Program = Program {
        header: CLASS,
        units: &[
            ("own.h", TABLE),
            (
                "m.cpp",
                r#"#include "dep/d.h"
#include "own.h"
namespace legacy{ struct F:B{}; }
int x=hit(legacy::F{},0);
int a=next();
int q=X<long>::m;
int z=sizeof(C<int>);
int main(){ return a*16+X<int>::m*4+X<long>::m+legacy::P<int>::NumOps-legacy::P<int>::Ops[2].k; }
"#,
            ),
        ],
    };
    let options = [OPS, "SRC=legacy::P::Ops", OPS, "SRC=legacy::P::NumOps", OPS, "SRC=X::m"];
    for standard in STANDARDS {
        for (mode, more) in [("", &[][..]), ("-ladders", LADDERS)] {
            let options = [more, &options].concat();
            let ran = Ran::new(&format!("changed{mode}"), CHANGED, standard, &options);
            ran.assert_refused(ORDER);
            assert_eq!(strs(ran.row(0), "variables"), ["X<int>::m", "X<long>::m"]);
            assert_eq!(states(&ran), ["used", "used", "not_constant"]);
            let line = "=X::m: the front end does not find it constant in ";
            assert!(ran.stdout.contains(line), "{}", ran.stdout);
            assert!(ran.stderr.contains("--allow-startup-order"), "{}", ran.stderr);
            assert!(!ran.stderr.contains(OPS), "{}", ran.stderr);
        }
    }
}

/// `v<int>` is a constant and `v<long>` runs `next`: the name means both.
#[test]
fn a_name_with_an_instantiation_that_runs_is_no_constant() {
    const MIXED: Program = Program {
        header: "inline int n; inline int next(){return ++n;}
template<class T> int v=sizeof(T)==4?3:next();
",
        units: &[(
            "m.cpp",
            "#include \"dep/d.h\"
namespace legacy{ struct E{}; }
int main(){ return v<int>+v<long>+sizeof(legacy::E); }
",
        )],
    };
    let ran = Ran::new("mixed", MIXED, "c++20", &[OPS, "SRC=v"]);
    ran.assert_refused(ORDER);
    assert_eq!(states(&ran), ["not_constant"]);
    assert_eq!(strs(ran.row(0), "accepted_constants"), [""; 0]);
    assert!(ran.stderr.contains("to accept it: --allow-startup-order "), "{}", ran.stderr);
}

/// Such an option is reported and changes nothing.
#[test]
fn an_option_that_names_nothing_there_is_unused() {
    const SINGLE: Program = Program {
        header: "",
        units: &[
            ("own.h", "namespace legacy{ template<class T> int v=3; }\n"),
            ("m.cpp", "#include \"own.h\"\nint main(){ return legacy::v<int>; }\n"),
            ("u.cpp", "namespace legacy{ struct F{}; }\n"),
        ],
    };
    // A misspelled name leaves the unit refused.
    let ran = Ran::new("misspelled", SIZE, "c++20", &[OPS, "SRC=legacy::P::NumOp"]);
    ran.assert_refused(ORDER);
    assert_eq!(states(&ran), ["unused"]);
    let nothing =
        "=legacy::P::NumOp: no variable of that name starts in a unit there that the edits reach";
    assert!(ran.stdout.contains(nothing), "{}", ran.stdout);

    // Declared constants do not start.
    let own = TABLE.replace(
        "static const Op Ops[]; static const decltype(sizeof(0)) NumOps;",
        "static constexpr Op Ops[]={1,2,3}; static constexpr decltype(sizeof(0)) NumOps=3;",
    );
    let own = own.lines().filter(|l| !l.contains(" P<T>::")).collect::<Vec<_>>().join("\n") + "\n";
    let own: &'static str = Box::leak(own.into_boxed_str());
    let units: &'static [_] = Box::leak(Box::new([("own.h", own), SIZE.units[1]]));
    let program = Program { header: "", units };
    let ran = Ran::new("declared", program, "c++20", &[OPS, "SRC=legacy::P::NumOps"]);
    ran.assert_published("none");
    assert_eq!(states(&ran), ["unused"]);
    assert_eq!(get_str(&ran.summary, "stop_reason"), Some("refusal_free"));

    // It starts alone, so the unit has no finding.
    let options = [OPS, "SRC/m.cpp=legacy::v", OPS, "SRC/u.cpp=legacy::v"];
    let ran = Ran::new("single", SINGLE, "c++20", &options);
    ran.assert_published("none");
    assert_eq!(states(&ran), ["unused", "unused"]);
    assert!(ran.stdout.contains("no unit there has the finding for it"), "{}", ran.stdout);
    assert!(
        ran.stdout.contains("no variable of that name starts in a unit there"),
        "{}",
        ran.stdout
    );
}

/// Runs with the two options in `src` and gives the exit status and the errors.
fn failed(tag: &str, units: &[(&str, &str)], given: &str) -> (i32, String) {
    let root = test_root(&format!("wp631-{tag}"));
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    for (name, text) in units {
        fs::write(src.join(name), text).unwrap();
    }
    let names: Vec<&str> = units.iter().map(|(n, _)| *n).collect();
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &names, "c++20");
    let mut args = os(&["migrate", "run", "-j", "1", "--from", "legacy", "--to", "acme"]);
    for (flag, path) in [("--db", cdb), ("--owned", src.clone()), ("--store", root.join("store"))] {
        args.push(flag.into());
        args.push(path.into_os_string());
    }
    args.push(OPS.into());
    args.push(given.replace("SRC", src.to_str().unwrap()).into());
    let (rc, _, stderr) = run_slip_env(&args, Some("1"));
    (rc, stderr)
}

/// Each unit has its own `hid`. The name means both, and each unit is asked for
/// itself: `b.cpp` stays refused.
#[test]
fn a_name_in_two_units_is_asked_in_each() {
    const HIDDEN: Program = Program {
        header: "inline int n; inline int next(){return ++n;}\n",
        units: &[
            (
                "a.cpp",
                "namespace legacy{ namespace{ template<class T> int hid=3; } }
int a(){ return legacy::hid<int>+legacy::hid<long>; }
",
            ),
            (
                "b.cpp",
                "#include \"dep/d.h\"
namespace legacy{ namespace{ template<class T> int hid=next(); } }
int main(){ return legacy::hid<int>+legacy::hid<long>; }
",
            ),
        ],
    };
    let option = "SRC=legacy::(anonymous namespace)::hid";
    let ran = Ran::new("hidden-in-two", HIDDEN, "c++20", &[OPS, option]);
    assert_eq!(ran.state(), "refused", "{}", ran.stderr);
    assert_eq!(states(&ran), ["not_constant"]);
    let by: Vec<_> = (0..2)
        .map(|i| (get_str(ran.row(i), "main").unwrap(), get_str(ran.row(i), "accepted_by")))
        .collect();
    assert!(by.iter().all(|(main, by)| main.ends_with("a.cpp") == by.is_some()), "{by:?}");
}

#[test]
fn a_named_constant_that_says_nothing_clear_is_an_error() {
    // Two specializations that only their constraints tell apart.
    const TWO: &str = "namespace legacy{ struct E{};
template<class T> struct X{ static int m; };
template<class T> requires(sizeof(T)==4) struct X<T>{ static int m; };
template<class T> requires(sizeof(T)==4) int X<T>::m=3;
template<class T> requires(sizeof(T)==8) struct X<T>{ static int m; };
template<class T> requires(sizeof(T)==8) int X<T>::m=4;
}
int a(){ return legacy::X<int>::m+legacy::X<long>::m; }
";
    let units = [("a.cpp", TWO)];
    let name = "legacy::X<type-parameter-0-0>::m";
    let (rc, stderr) = failed("two-of-a-name", &units, &format!("SRC={name}"));
    assert_eq!(rc, 3, "{stderr}");
    assert!(stderr.contains("more than one variable of that name starts there"), "{stderr}");
    // The refusal gives no line that would end in that error.
    let (rc, stderr) = failed("two-unnamed", &units, "SRC=legacy::E");
    assert_eq!(rc, 0, "{stderr}");
    assert!(stderr.contains("to accept it: --allow-startup-order "), "{stderr}");
    assert!(!stderr.contains(&format!("{OPS} ")), "{stderr}");

    let (rc, stderr) = failed("no-file", &units, "SRC/no.cpp=legacy::v");
    assert_eq!(rc, 3, "{stderr}");
    assert!(stderr.contains("src/no.cpp"), "{stderr}");
    for malformed in ["SRC/a.cpp", "SRC/a.cpp=", "=legacy::v"] {
        let (rc, stderr) = failed("malformed", &units, malformed);
        assert_eq!(rc, 2, "{stderr}");
        assert!(stderr.contains("needs `<path>=<variable>`"), "{stderr}");
    }
}
