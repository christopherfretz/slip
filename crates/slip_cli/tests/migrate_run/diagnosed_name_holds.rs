//! WP-938 (`docs/wp/WP-938.md`): an image has an error at a place that no edit
//! touches. What the source's parse found there stays, if it moves, and nothing
//! else does (`spec/landed/migrate/WP-938.md`).
//!
//! Each program returns 0 from the sources and from the published image (checked by
//! `run_between`), with Clang 19, GCC 14, and GCC 13 where it is installed. All go from `app` to
//! `lib`, which a read-only header has already.
use super::reach_holds::{End, Ran, run_between};
use super::wp463_ladders::{report, rows};
use super::wp636_stays::control;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];

/// The read-only header.
const LIB: &str = "#pragma once\nnamespace lib { struct Present {}; }\n";
const SCALED: &str = "inline int scaled(int a, int b, int c) { return a * b + c; }\n";
const OTHER: &str = "inline int other() { return 0; }\n";

/// `app::Box` calls `name` with an argument that depends on `T`, so nothing can be
/// written there. `before` and `after` are in `app` around it.
fn calls(name: &str, before: &str, after: &str) -> String {
    format!(
        "#pragma once
#include \"dep/lib.h\"
namespace app {{
{before}template <class T> struct Box {{
  T m;
  int value(int a, int b) const {{ return {name}(a, b, this->m); }}
}};
{after}}}
"
    )
}
const USES_BOX: &str = "#include \"box.h\"
int main() { app::Box<int> box{4}; return box.value(2, 3) - 10 + app::other(); }
";
const BOX: &str = "stay app::Box\n";

/// The body of `COUNT_OF` pastes the name of an enumerator. `app::d::Other` stays,
/// so the qualifier in the body does.
const COUNTS: &str = "#pragma once
#include \"dep/lib.h\"
namespace app { namespace d {
enum { N_X_COUNT = 3 };
enum { N_X_LIMIT = 4 };
enum Other { N_Y_COUNT = 5, N_Y_LIMIT = 6 };
} }
#define COUNT_OF(NAME) static_cast<int>(app::d::N_##NAME##_COUNT)
#define LIMIT_OF(NAME) static_cast<int>(app::d::N_##NAME##_LIMIT)
#define SUM_OF(NAME) (COUNT_OF(NAME) + LIMIT_OF(NAME))
namespace app { inline int more() { return 0; } }
";
const ENUM: &str = "stay app::d::Other\n";
const UNNAMED: &str = "app::d::(anonymous enum)";

fn at(tag: &str, files: &[(&str, &str)], policy: &str, standard: &str) -> Ran {
    let files = [&[("dep/lib.h", LIB)], files].concat();
    run_between(["app", "lib"], &format!("wp938-{tag}"), &files, policy, standard)
}

/// The names in `list` of `row`, each with the string at `key`.
fn named<'a>(row: &'a Value, list: &str, key: &str) -> Vec<[&'a str; 2]> {
    let mut named: Vec<_> =
        rows(row, list).iter().map(|v| ["name", key].map(|key| get_str(v, key).unwrap())).collect();
    named.sort_unstable();
    named
}

/// The second plan is published. Its only step held `held`, for the errors at
/// `places`: the file, what the message has, and whether the name is pasted.
fn holds(ran: &Ran, stayers: &[&str], movers: u64, held: &[&str], places: &[(&str, &str, bool)]) {
    let stayers = stayers.to_vec();
    let end = End { stop: "refusal_free", stayers, movers, plans: 2, judgments: 2 };
    assert_eq!(ran.end(), end, "{}", ran.out);
    let [stay] = rows(control(&ran.summary), "stays") else { panic!("{}", ran.out) };
    let held: Vec<_> = held.iter().map(|&name| [name, "diagnosed_name"]).collect();
    assert_eq!(named(stay, "units", "reason"), held);
    assert!(rows(stay, "files").is_empty(), "{stay:?}");
    let errors = rows(stay, "errors");
    assert_eq!(errors.len(), places.len(), "{errors:?}");
    for (path, message, pasted) in places {
        let hit = errors.iter().any(|error| {
            get_str(error, "path").unwrap().ends_with(path)
                && get_str(error, "message").unwrap().contains(message)
                && get_field(error, "pasted") == Some(&Value::Bool(*pasted))
        });
        assert!(hit, "{path} {message}: {errors:?}");
    }
    // The rows that asked for the hold have a place, so it can be told whether the
    // hold cleared them.
    let [entry] = rows(control(&ran.summary), "holds") else { panic!("{}", ran.out) };
    assert_eq!(get_str(entry, "state"), Some("cleared"), "{entry:?}");
    assert!(rows(entry, "origin").iter().all(|row| get_str(row, "path").is_some()), "{entry:?}");
}

/// Shape 1. A class template stays, and the function that it calls would have moved.
/// The error is at the call, which has no candidate.
#[test]
fn wp938_a_function_stays_for_the_call_that_does_not_find_it() {
    let header = calls("scaled", SCALED, OTHER);
    let files = [("box.h", header.as_str()), ("main.cpp", USES_BOX)];
    for standard in STANDARDS {
        let ran = at("call", &files, BOX, standard);
        let scaled = "app::scaled(int, int, int)";
        holds(&ran, &["app::Box", scaled], 1, &[scaled], &[("/box.h", "'scaled'", false)]);
        assert!(ran.patch().contains("lib::other()"), "{}", ran.patch());
    }
}

/// The lookup at the template finds nothing: the function is declared after it. Only
/// the call in the specialization finds it, through its argument.
#[test]
fn wp938_a_function_that_only_the_specialization_finds_stays() {
    let header = "#pragma once
namespace app {
struct Num { int n; };
template <class T> struct Box { T m; int value() const { return scaled(m); } };
inline int scaled(Num a) { return a.n - 7; }
inline int other() { return 0; }
}
";
    let main = "#include \"box.h\"
int main() { app::Box<app::Num> box{{7}}; return box.value() + app::other(); }
";
    let policy = [BOX, "stay app::Num\n"].concat();
    for standard in STANDARDS {
        let ran = at("argument", &[("box.h", header), ("main.cpp", main)], &policy, standard);
        let scaled = "app::scaled(app::Num)";
        let stayers = ["app::Box", "app::Num", scaled];
        holds(&ran, &stayers, 1, &[scaled], &[("/box.h", "'scaled'", false)]);
    }
}

/// The lookup at the template found two functions, and the call takes one of them.
/// Both stay.
#[test]
fn wp938_all_the_declarations_that_a_call_was_looked_up_to_stay() {
    let long = "inline int scaled(int a, int b, long c) { return a + b + static_cast<int>(c); }\n";
    let header = calls("scaled", &[SCALED, long].concat(), OTHER);
    let files = [("box.h", header.as_str()), ("main.cpp", USES_BOX)];
    let both = ["app::scaled(int, int, int)", "app::scaled(int, int, long)"];
    for standard in STANDARDS {
        let ran = at("overloads", &files, BOX, standard);
        let stayers = ["app::Box", both[0], both[1]];
        holds(&ran, &stayers, 1, &both, &[("/box.h", "'scaled'", false)]);
    }
}

/// Shape 2. The name is pasted and written nowhere: the error has only the place of
/// the invocation.
#[test]
fn wp938_an_unnamed_enumeration_stays_for_the_enumerator_that_a_macro_pastes() {
    let main = "#include \"counts.h\"
int main() { return COUNT_OF(X) + COUNT_OF(Y) - 8 + app::more(); }
";
    for standard in STANDARDS {
        let ran = at("pasted", &[("counts.h", COUNTS), ("main.cpp", main)], ENUM, standard);
        let places = [("/main.cpp", "'N_X_COUNT'", true)];
        // The other unnamed enumeration, that nothing names here, moves.
        holds(&ran, &[UNNAMED, "app::d::Other"], 2, &[UNNAMED], &places);
    }
}

/// One invocation pastes names of two units. No error says which name it is about,
/// so both stay for each.
#[test]
fn wp938_all_that_one_invocation_pastes_stays() {
    let main = "#include \"counts.h\"
int main() { return SUM_OF(X) + SUM_OF(Y) - 18 + app::more(); }
";
    for standard in STANDARDS {
        let ran = at("pasted-two", &[("counts.h", COUNTS), ("main.cpp", main)], ENUM, standard);
        let places = [("/main.cpp", "'N_X_COUNT'", true), ("/main.cpp", "'N_X_LIMIT'", true)];
        let stayers = [UNNAMED, UNNAMED, "app::d::Other"];
        holds(&ran, &stayers, 1, &[UNNAMED, UNNAMED], &places);
        let [stay] = rows(control(&ran.summary), "stays") else { panic!("{}", ran.out) };
        assert!(rows(stay, "errors").iter().all(|error| rows(error, "keys").len() == 2));
    }
}

/// Two readers with an error each: one step holds what both name.
#[test]
fn wp938_one_step_holds_what_the_errors_of_two_readers_name() {
    let header = calls("scaled", SCALED, OTHER);
    let main = "#include \"box.h\"
int count();
int main() { app::Box<int> box{4}; return box.value(2, 3) - 10 + app::other() + count(); }
";
    let count = "#include \"counts.h\"
int count() { return COUNT_OF(X) + COUNT_OF(Y) - 8 + app::more(); }
";
    let files =
        [("box.h", &*header), ("counts.h", COUNTS), ("count.cpp", count), ("main.cpp", main)];
    for standard in STANDARDS {
        let ran = at("readers", &files, &[BOX, ENUM].concat(), standard);
        let scaled = "app::scaled(int, int, int)";
        let places = [("/box.h", "'scaled'", false), ("/count.cpp", "'N_X_COUNT'", true)];
        let stayers = ["app::Box", UNNAMED, "app::d::Other", scaled];
        holds(&ran, &stayers, 3, &[UNNAMED, scaled], &places);
    }
}

/// What the call finds is in a read-only header and does not move. The class around
/// the error stays, as before the rule.
#[test]
fn wp938_a_name_of_a_read_only_header_holds_nothing() {
    let header = calls("fixed", "", &[OTHER, "inline int keep() { return 0; }\n"].concat());
    let lib = format!("{LIB}namespace app {{ {} }}\n", SCALED.replace("scaled", "fixed").trim());
    let files = [("dep/lib.h", lib.as_str()), ("box.h", &header), ("main.cpp", USES_BOX)];
    for standard in STANDARDS {
        let names = ["app", "lib"];
        let ran = run_between(names, "wp938-read-only", &files, "stay app::keep()\n", standard);
        let stayers = vec!["app::Box", "app::keep()"];
        let end = End { stop: "refusal_free", stayers, movers: 1, plans: 2, judgments: 2 };
        assert_eq!(ran.end(), end, "{}", ran.out);
        let [stay] = rows(control(&ran.summary), "stays") else { panic!("{}", ran.out) };
        assert_eq!(named(stay, "units", "reason"), [["app::Box", "diagnostic"]]);
        assert!(get_field(stay, "errors").is_none(), "{stay:?}");
        // The error is the same as in the first shape.
        let refutations = rows(&rows(report(&ran.summary), "blame")[0], "refutations");
        assert!(refutations.iter().all(|row| get_str(row, "blame") == Some("unedited")));
    }
}
