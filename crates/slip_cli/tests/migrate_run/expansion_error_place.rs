//! WP-898 (`docs/wp/WP-898.md`): an error inside a macro expansion has its caret
//! on a pasted token, which is written nowhere. It is put on the one refused
//! place that begins where the invocation begins, and only what that place was
//! found to name stays (`spec/migrate.md` §11.9, the last section of
//! `spec/landed/migrate/WP-884.md`).
//!
//! Each program returns 0 from the sources and from the published image, with
//! Clang 19, GCC 14, and GCC 13 where it is installed. All go from `app` to
//! `lib`, which a read-only header has already.
use super::reach_holds::{End, Ran, run_between};
use super::wp463_ladders::{report, rows};
use super::wp636_stays::control;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];

/// The read-only header.
const LIB: &str = "namespace lib { struct Present {}; }\n";
/// The name that the body makes is found in `app`, around the use.
const KIND: &str = "#define KIND(Name) n += static_cast<int>(SCHED_##Name);\n";
const DEF: &str = "KIND(one)\nKIND(two)\n";

fn at(files: &[(&'static str, &str)], tag: &str, policy: &str, standard: &str) -> Ran {
    run_between(["app", "lib"], &format!("wp898-{tag}"), files, policy, standard)
}

/// `app::count()` stays and names the enumerators in the invocations of the
/// macro `kind`. `more` is in `app` beside them.
fn count(kind: &str, more: &str, lines: &str) -> String {
    format!(
        "#include \"dep/lib.h\"
namespace app {{
enum Sched {{ SCHED_one, SCHED_two, SCHED_unknown }};
{more}int count();
inline int other() {{ return 0; }}
}}
int app::count() {{
  int n = 0;
{kind}{lines}  return n - 1 + static_cast<int>(SCHED_unknown) - 2;
}}
int main() {{ return app::count() + app::other(); }}
"
    )
}
const INCLUDE: &str = "#include \"kinds.def\"\n";

/// The errors of the first image that were put on a refused place, as the file
/// and the start of the place, and how many rows that image has.
fn placed(ran: &Ran) -> (Vec<(String, u64)>, usize) {
    let refutations = rows(&rows(report(&ran.summary), "blame")[0], "refutations");
    let by_rule = refutations.iter().filter(|row| {
        let via = get_field(row, "evidence").and_then(|e| get_str(e, "via"));
        via == Some("refused_place")
    });
    let places = by_rule.map(|row| {
        assert_eq!(get_str(row, "blame"), Some("unedited"), "{row:?}");
        let target = get_field(row, "target").unwrap();
        let path = get_str(target, "path").unwrap().rsplit_once('/').unwrap().1;
        (path.to_owned(), get_u64(target, "lo").unwrap())
    });
    let mut places: Vec<_> = places.collect();
    places.sort_unstable();
    (places, refutations.len())
}

/// The second plan is published with `held` as its only stay, for what the source
/// found at the errors (WP-938), and no file.
fn stays_for(ran: &Ran, tag: &str, stayers: &[&str], movers: u64, held: &[&str]) {
    let end =
        End { stop: "refusal_free", stayers: stayers.to_vec(), movers, plans: 2, judgments: 2 };
    assert_eq!(ran.end(), end, "{tag}: {}", ran.out);
    let [stay] = rows(control(&ran.summary), "stays") else { panic!("{tag}: {}", ran.out) };
    let mut units: Vec<_> = rows(stay, "units")
        .iter()
        .map(|unit| ["name", "reason"].map(|key| get_str(unit, key).unwrap()))
        .collect();
    units.sort_unstable();
    let held: Vec<_> = held.iter().map(|&name| [name, "diagnosed_name"]).collect();
    assert_eq!(units, held, "{tag}");
    assert!(rows(stay, "files").is_empty(), "{tag}: {stay:?}");
}

/// The same, and all errors are put on the refused names of `places`.
fn holds(
    ran: &Ran,
    tag: &str,
    stayers: &[&str],
    movers: u64,
    held: &[&str],
    places: &[(&str, u64)],
) {
    stays_for(ran, tag, stayers, movers, held);
    let places: Vec<_> = places.iter().map(|&(path, lo)| (path.to_owned(), lo)).collect();
    assert_eq!(placed(ran), (places.clone(), places.len()), "{tag}");
}

/// The run holds the whole file, as before the rule.
fn holds_the_file(ran: &Ran, tag: &str, stayers: &[&str]) {
    let stayers = stayers.to_vec();
    let end = End { stop: "base_verified", stayers, movers: 0, plans: 2, judgments: 2 };
    assert_eq!(ran.end(), end, "{tag}: {}", ran.out);
    let [stay] = rows(control(&ran.summary), "stays") else { panic!("{tag}: {}", ran.out) };
    assert_eq!(rows(stay, "files").len(), 1, "{tag}: {stay:?}");
    assert_eq!(placed(ran).0, [], "{tag}");
}

const COUNT: &str = "stay app::count()\n";
const SCHED: [&str; 2] = ["app::Sched", "app::count()"];
const IN_DEF: [(&str, u64); 2] = [("kinds.def", 0), ("kinds.def", 10)];

/// The body of the macro is in the source, the invocations in a file of its own.
#[test]
fn wp898_an_enumeration_stays_for_the_names_that_an_invocation_pastes() {
    let main = count(KIND, "", INCLUDE);
    let files = [("dep/lib.h", LIB), ("kinds.def", DEF), ("main.cpp", &main)];
    for standard in STANDARDS {
        let ran = at(&files, "source", COUNT, standard);
        holds(&ran, standard, &SCHED, 1, &["app::Sched"], &IN_DEF);
        let patch = ran.patch();
        assert!(
            patch.contains("+int main() { return app::count() + lib::other(); }"),
            "{standard}: {patch}"
        );
    }
}

/// Nothing can be written in the body, and the refused place is the invocation
/// again.
#[test]
fn wp898_the_body_of_the_macro_can_be_in_a_read_only_header() {
    let (lib, main) = ([LIB, KIND].concat(), count("", "", INCLUDE));
    let files = [("dep/lib.h", lib.as_str()), ("kinds.def", DEF), ("main.cpp", &main)];
    for standard in STANDARDS {
        let ran = at(&files, "read-only", COUNT, standard);
        holds(&ran, standard, &SCHED, 1, &["app::Sched"], &IN_DEF);
    }
}

/// The numbers of names in the errors of the first image that were put on no place
/// because of them.
fn ambiguous(ran: &Ran) -> Vec<u64> {
    let refutations = rows(&rows(report(&ran.summary), "blame")[0], "refutations").iter();
    let evidence = refutations.filter_map(|row| {
        let evidence = get_field(row, "evidence")?;
        let by_rule = get_str(evidence, "via") == Some("refused_place_ambiguous");
        by_rule.then(|| {
            assert_eq!(get_str(row, "blame"), Some("unattributed"), "{row:?}");
            get_u64(evidence, "refused_names").unwrap()
        })
    });
    evidence.collect()
}

/// The invocation that is written is the outer one. The names of all the
/// invocations in its body are refused there. With two of them no refused place is
/// named, and the enumeration stays for what the source found there (WP-938).
#[test]
fn wp898_the_place_is_the_outermost_invocation() {
    for (tag, body, lines) in [
        ("outer-one", "X(one)", "ALL(KIND)\nKIND(two)\n"),
        ("outer-two", "X(one) X(two)", "ALL(KIND)\n"),
    ] {
        let kind = format!("{KIND}#define ALL(X) {body}\n");
        let main = count(&kind, "", lines);
        let files = [("dep/lib.h", LIB), ("main.cpp", &main)];
        let place = |of| ("main.cpp", main.rfind(of).unwrap() as u64);
        for standard in STANDARDS {
            let ran = at(&files, tag, COUNT, standard);
            if tag == "outer-one" {
                let places = [place("ALL(KIND)"), place("KIND(two)")];
                holds(&ran, tag, &SCHED, 1, &["app::Sched"], &places);
            } else {
                stays_for(&ran, tag, &SCHED, 1, &["app::Sched"]);
                assert_eq!(ambiguous(&ran), [2; 2], "{}", ran.out);
            }
        }
    }
}

/// The marks of each error of the first image.
fn marks(ran: &Ran) -> Vec<Vec<&str>> {
    let refutations = rows(&rows(report(&ran.summary), "blame")[0], "refutations").iter();
    let marks = refutations.map(|row| rows(get_field(row, "evidence").unwrap(), "sites").iter());
    marks.map(|sites| sites.map(|site| get_str(site, "kind").unwrap()).collect()).collect()
}

/// Known limit. The name is refused at an outermost invocation without
/// parentheses, and the error has no mark of such an invocation.
#[test]
fn wp898_known_limit_an_outermost_macro_without_parameters_holds_the_file() {
    let kind = format!("{KIND}#define ALL KIND(one) KIND(two)\n");
    let main = count(&kind, "", "ALL\n");
    let files = [("dep/lib.h", LIB), ("main.cpp", &main)];
    for standard in STANDARDS {
        let ran = at(&files, "object-like", COUNT, standard);
        holds_the_file(&ran, standard, &["app::Sched", "app::count()", "app::other()"]);
        assert_eq!(marks(&ran), [[""; 0]; 2]);
    }
}

/// A place at which two names were refused is not taken, even if the image loses
/// both of them: no error says so. The same holds if two macros give the one
/// invocation in a file a name each. All that the source found there stays (WP-938).
#[test]
fn wp898_an_invocation_that_loses_both_of_its_names_holds_what_they_name() {
    let more = "inline int zero_one() { return 0; }\ninline int zero_two() { return 0; }\n";
    let body = "#define KIND(Name) n += static_cast<int>(SCHED_##Name) + zero_##Name();\n";
    let twice = format!("{INCLUDE}#undef KIND\n#define KIND(Name) n += zero_##Name();\n{INCLUDE}");
    let held = ["app::Sched", "app::zero_one()", "app::zero_two()"];
    let stayers = [held[0], "app::count()", held[1], held[2]];
    for (tag, kind, lines) in [("two-names", body, INCLUDE), ("two-macros", KIND, &twice)] {
        let main = count(kind, more, lines);
        let files = [("dep/lib.h", LIB), ("kinds.def", DEF), ("main.cpp", &main)];
        for standard in STANDARDS {
            let ran = at(&files, tag, COUNT, standard);
            stays_for(&ran, tag, &stayers, 1, &held);
            assert_eq!(ambiguous(&ran), [2; 4], "{tag}: {}", ran.out);
        }
    }
}

/// A name is one name however often the body has it, and whatever it was found to
/// name: here one enumeration, and two functions.
#[test]
fn wp898_a_name_that_a_body_pastes_twice_is_one_name() {
    let twice = "#define KIND(Name) n += static_cast<int>(SCHED_##Name) * \
                 static_cast<int>(SCHED_##Name);\n";
    let overloads = "#define KIND(Name) n += pick_##Name(0) + pick_##Name('a');\n";
    let picks: String = ["one", "two"]
        .map(|kind| {
            let pick = |of, value| format!("inline int pick_{kind}({of}) {{ return {value}; }}\n");
            [pick("int", 0), pick("char", u8::from(kind == "two"))].concat()
        })
        .concat();
    let both = ["one(char)", "one(int)", "two(char)", "two(int)"];
    let both = both.map(|name| format!("app::pick_{name}"));
    let both = both.each_ref().map(String::as_str);
    let all = [&["app::count()"], &both[..]].concat();
    for (tag, kind, more, stayers, movers, held) in [
        ("twice", twice, "", &SCHED[..], 1, &["app::Sched"][..]),
        ("overloads", overloads, &picks, &all, 2, &both),
    ] {
        let main = count(kind, more, INCLUDE);
        let files = [("dep/lib.h", LIB), ("kinds.def", DEF), ("main.cpp", &main)];
        let places = [IN_DEF[0], IN_DEF[0], IN_DEF[1], IN_DEF[1]];
        for standard in STANDARDS {
            let ran = at(&files, tag, COUNT, standard);
            holds(&ran, tag, stayers, movers, held, &places);
        }
    }
}

/// `app::f()` stays and names functions of `app` in the invocations of `KIND`. Of
/// those only `e_` is lost: argument lookup finds the others for the `C` in `h.h`.
fn beside_argument_lookup(kinds: &[&str], prefixes: &[&str]) -> [(&'static str, String); 4] {
    let each = |line: &dyn Fn(&str) -> String| kinds.iter().map(|k| line(k)).collect::<String>();
    let found = prefixes
        .iter()
        .map(|p| each(&|kind| format!("inline int {p}_{kind}(C) {{ return 0; }}\n")));
    let header = format!(
        "#pragma once\nnamespace app {{\nstruct C {{}};\n{}}}\n",
        found.collect::<String>()
    );
    let calls = prefixes.iter().flat_map(|p| [*p, "_##Name(c) + "]).collect::<String>();
    let main = format!(
        "#include \"dep/lib.h\"
#include \"h.h\"
namespace app {{
{}int f();
}}
int app::f() {{
  int n = 0;
  app::C c;
#define KIND(Name) n += {calls}e_##Name();
{INCLUDE}  return n;
}}
int main() {{ return app::f(); }}
",
        each(&|kind| format!("inline int e_{kind}() {{ return 0; }}\n"))
    );
    let lines = each(&|kind| format!("KIND({kind})\n"));
    [("dep/lib.h", LIB.into()), ("h.h", header), ("kinds.def", lines), ("main.cpp", main)]
}

/// Known loss. The body pastes a name that is lost and one that argument lookup still
/// finds. Both are refused at the invocation, and the error does not say which one
/// failed. So no refused place is named, and all that the source found there stays
/// (WP-938), also what `h.h` has. The `e_` functions would be enough.
#[test]
fn wp898_known_loss_an_invocation_with_two_refused_names_holds_both() {
    let two =
        ["app::d_one(app::C)", "app::d_two(app::C)", "app::e_one()", "app::e_two()", "app::f()"];
    let five = [
        "app::a_one(app::C)",
        "app::b_one(app::C)",
        "app::c_one(app::C)",
        "app::d_one(app::C)",
        "app::e_one()",
        "app::f()",
    ];
    for (tag, kinds, prefixes, stayers, movers) in [
        ("two", &["one", "two"][..], &["d"][..], &two[..], 1),
        ("five", &["one"], &["a", "b", "c", "d"], &five, 1),
    ] {
        let files = beside_argument_lookup(kinds, prefixes);
        let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
        for standard in STANDARDS {
            let ran = at(&files, tag, "stay app::f()\n", standard);
            let end = ran.end();
            let ended = (end.stop, end.stayers, end.movers);
            assert_eq!(ended, ("refusal_free", stayers.to_vec(), movers), "{tag}: {}", ran.out);
            assert_eq!(placed(&ran).0, [], "{tag}");
            assert_eq!(ambiguous(&ran), vec![prefixes.len() as u64 + 1; kinds.len()], "{tag}");
        }
    }
}

/// The name `app::diag` is refused in the body of the macro, for the two enumerations
/// found through it. The error has the mark of its invocation and no other: the front
/// end gives it no range, which would begin at `app` in the body. So no refused place
/// is named. What the source found for the pasted name stays (WP-938), and the rest of
/// the file moves.
#[test]
fn wp898_a_qualifier_refused_in_the_body_of_a_macro_holds_what_is_pasted_after_it() {
    let main = "#include \"dep/lib.h\"
namespace app {
namespace diag { enum Common { NUM_COMMON = 1 }; enum Driver { NUM_DRIVER = 2 }; }
inline int other() { return 0; }
}
#define CHECK(NAME) static_assert(app::diag::NUM_##NAME > 0, \"\");
CHECK(COMMON)
CHECK(DRIVER)
int main() { return app::other(); }
";
    let files = [("dep/lib.h", LIB), ("main.cpp", main)];
    for standard in STANDARDS {
        let ran = at(&files, "family", "stay app::diag::Common\n", standard);
        let stayers = ["app::diag::Common", "app::diag::Driver"];
        stays_for(&ran, standard, &stayers, 1, &["app::diag::Driver"]);
        assert_eq!(placed(&ran), (vec![], 1), "{standard}");
        assert_eq!(marks(&ran), [["Expansion"]]);
    }
}

/// Two sources read the header with the names. What each has beside it moves.
#[test]
fn wp898_what_the_readers_of_the_names_have_beside_them_moves() {
    let own = format!(
        "#pragma once
#include \"dep/lib.h\"
namespace app {{
enum Sched {{ SCHED_one, SCHED_two }};
int count();
inline int other() {{ return 0; }}
}}
{KIND}inline int app::count() {{
  int n = 0;
{INCLUDE}  return n - 1;
}}
"
    );
    let a = "#include \"own.h\"\nnamespace app { int local() { return 0; } }\n\
             int a() { return app::count() + app::local(); }\n";
    let main = "#include \"own.h\"\nint a();\nnamespace app { int mine() { return 0; } }\n\
                int main() { return a() + app::count() + app::other() + app::mine(); }\n";
    let files =
        [("dep/lib.h", LIB), ("kinds.def", DEF), ("own.h", &own), ("a.cpp", a), ("main.cpp", main)];
    let places = [IN_DEF[0], IN_DEF[0], IN_DEF[1], IN_DEF[1]];
    for standard in STANDARDS {
        let ran = at(&files, "readers", COUNT, standard);
        holds(&ran, standard, &SCHED, 3, &["app::Sched"], &places);
    }
}

const FAR: &str = "#pragma once\nnamespace app { inline int far() { return 0; } }\n";

/// `links` functions and a last one. Each names the next in an invocation that
/// pastes the name, and a policy holds the first. `far` is in a header of its own.
fn chain(links: usize) -> (String, String) {
    let lib = format!("{LIB}#define CALL(N) f##N()\n");
    let last = format!("inline int f{links}() {{ return 0; }}\n");
    let each: Vec<_> = (0..links)
        .rev()
        .map(|i| format!("inline int f{i}() {{ return CALL({}); }}\n", i + 1))
        .collect();
    let main = format!(
        "#include \"dep/lib.h\"
#include \"far.h\"
namespace app {{
{last}{}inline int other() {{ return 0; }}
}}
int main() {{ return app::f0() + app::far() + app::other(); }}
",
        each.concat()
    );
    (lib, main)
}

/// Each function that stays loses the next name, so each link costs a plan and a
/// judgment. Nothing else stays. Before the rule all of `main.cpp` stayed after two.
#[test]
fn wp898_a_chain_of_pasted_names_costs_a_plan_for_each_link() {
    let (lib, main) = chain(3);
    let files = [("dep/lib.h", lib.as_str()), ("far.h", FAR), ("main.cpp", &main)];
    for standard in STANDARDS {
        let ran = at(&files, "chain", "stay app::f0()\n", standard);
        let stayers = vec!["app::f0()", "app::f1()", "app::f2()", "app::f3()"];
        let end = End { stop: "refusal_free", stayers, movers: 2, plans: 4, judgments: 4 };
        assert_eq!(ran.end(), end, "{standard}: {}", ran.out);
    }
}

/// Known limit, and a loss. The budget of 40 judgments ends a chain of 39 links as
/// it ends the chains of WP-884, and nothing is published. Before the rule `far`
/// moved, for the first error held the whole of `main.cpp`.
#[test]
fn wp898_known_limit_a_chain_longer_than_the_budget_publishes_nothing() {
    for (links, stop, movers, plans) in [(38, "refusal_free", 2, 39), (39, "base_verified", 0, 40)]
    {
        let (lib, main) = chain(links);
        let files = [("dep/lib.h", lib.as_str()), ("far.h", FAR), ("main.cpp", &main)];
        let ran = at(&files, &format!("chain-{links}"), "stay app::f0()\n", "c++17");
        let end = ran.end();
        assert_eq!((end.stop, end.movers, end.plans), (stop, movers, plans), "{}", ran.out);
    }
}
