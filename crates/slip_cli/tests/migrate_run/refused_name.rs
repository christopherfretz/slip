//! WP-787 (`spec/landed/migrate/WP-787.md`). The plan refuses to write a name,
//! and the image has an error or a difference there. What the name refers to
//! stays, and the rest still moves. The body of a macro has one refusal for all
//! its uses, which names all that any of them needs.
//!
//! Each program returns 3, built with Clang and with GCC, before the run and in
//! what it publishes.
use super::refused_openings::{ENGINE, Files, LADDERS, ORDINARY, Ran, STANDARDS, header, run};
use super::wp463_ladders::rows;
use super::wp630_known_base::both_gcc;
use super::wp636_stays::{control, moved};
use super::*;

/// `put(long)` is in the read-only header, so it stays.
const WIDE: &str = "struct Wide { long w; };\n";
const PUT: &str = "inline int put(Wide x) { return x.w + 1; }\n#define PUT(x) (put(x) + 0)\n";
/// Two functions that move. A class of the read-only header holds the uses.
const LOW: &str = "constexpr int low(int n) { return n < 4; }
inline int low(Wide x) { return x.w < 4; }
#define LOW(n) (low(n) + 0)\n";
const FREE: &str = "inline int three() { return 3; }\n";

/// The units of a stay and why, sorted, as `reason: name`.
type Stay<'a> = &'a [&'a str];

/// What stayed after each judgment, in the order of the judgments.
fn stayed(ran: &Ran) -> Vec<Vec<String>> {
    let stays = rows(control(&ran.summary), "stays").iter().map(|stay| {
        let units = rows(stay, "units").iter().map(|unit| {
            let name = get_str(unit, "name").unwrap().replace("legacy::", "");
            format!("{}: {name}", get_str(unit, "reason").unwrap())
        });
        let mut units: Vec<_> = units.collect();
        units.sort_unstable();
        units
    });
    stays.collect()
}

/// The engine makes `kept` stay, a judgment each. Then `moves` units move, and
/// it publishes `changed`.
fn ends(
    tag: &str,
    files: &Files,
    options: &[&str],
    kept: &[Stay<'_>],
    (moves, changed): (u64, &[&str]),
) {
    let gcc = both_gcc();
    for standard in STANDARDS {
        let ran = run(&format!("name-{tag}"), files, standard, options, &gcc);
        assert_eq!(stayed(&ran), kept, "{tag} {standard}");
        assert_eq!(ran.stop(), "refusal_free", "{tag} {standard}");
        assert_eq!(
            (moved(&ran.summary), &*ran.published(files)),
            (moves, changed),
            "{tag} {standard}"
        );
    }
}

fn with_main(body: &str, main: &str) -> Files {
    let mut files = header(body, false);
    files.push(("m.cpp", format!("#include \"a.h\"\n{main}")));
    files
}

/// `one` needs `put(long)`, which stays, so it stays with it. `two` finds
/// `put(Wide)` through its argument. The refusal in the body names both.
fn holders() -> Files {
    let uses = "inline int one(long x) { return PUT(x); }
inline int two(Wide x) { return PUT(x); }\n";
    let main = "int main() {
  return legacy::one(1) == 2 && legacy::two(legacy::Wide{2}) == 3 ? legacy::three() : 1;
}\n";
    with_main(&[WIDE, PUT, uses, FREE].concat(), main)
}
const OVERLOAD: Stay<'_> = &["diagnostic: put(Wide)"];

/// Of the functions that the refusal names, only the one around the error stays.
/// `Wide` moves without `put(Wide)`, so `two` has the next error and stays then.
#[test]
fn a_refusal_that_names_several_holds_the_one_around_the_error() {
    let kept: [Stay<'_>; 3] =
        [OVERLOAD, &["refused_name: one(long)"], &["refused_name: two(Wide)"]];
    ends("holders", &holders(), ENGINE, &kept, (2, &["a.h", "m.cpp"]));
}

/// The functions `n0`, `n1` and `n2` each need `put(long)`. `wide` does not,
/// and the refusal names it too.
fn several() -> Files {
    let uses = "inline int wide(Wide x) { return PUT(x); }
inline int n0(long x) { return PUT(x); }
inline int n1(long x) { return PUT(x); }
inline int n2(long x) { return PUT(x); }\n";
    let main = "int main() {
  int all = legacy::wide(legacy::Wide{2}) + legacy::n0(1) + legacy::n1(1) + legacy::n2(1);
  return all == 9 ? legacy::three() : 1;
}\n";
    with_main(&[WIDE, PUT, uses, FREE].concat(), main)
}

/// The first is tried alone, since its error can cause others. If the reader
/// still has errors, all those around them stay at once: two judgments, however
/// many there are.
#[test]
fn the_judgments_do_not_grow_with_the_units_that_a_refusal_names() {
    let kept: [Stay<'_>; 3] = [
        OVERLOAD,
        &["refused_name: wide(Wide)"],
        &["refused_name: n0(long)", "refused_name: n1(long)", "refused_name: n2(long)"],
    ];
    ends("several", &several(), ENGINE, &kept, (2, &["a.h", "m.cpp"]));
}

/// The class stays and `use` moves. The error in the class causes one in `use`,
/// which the compiler reports first or last. What the name refers to stays,
/// and not `use`, which would cure nothing.
#[test]
fn what_a_refused_name_refers_to_stays_before_the_users_of_its_error() {
    let constant = "  static constexpr int one(int n) { return LOW(n); }\n";
    let default = "  template <class T, int N = LOW(3)> static int one(T n) { return n + N; }\n";
    let two = "  static int two(Wide x) { return LOW(x); }\n";
    for (tag, one, used) in [
        ("constant", constant, "static_assert(Fn::one(3) == 1, \"\"); return 1;"),
        ("default", default, "return Fn::one(0);"),
    ] {
        let class = format!("class Fn {{\npublic:\n  int n = 2;\n{one}{two}}};\n");
        let used = format!("inline int use() {{ {used} }}\n");
        let main = "int main() {
  return legacy::use() + legacy::Fn::two(legacy::Wide{2}) == 2 ? legacy::three() : 1;
}\n";
        let files = with_main(&[WIDE, LOW, &class, &used, FREE].concat(), main);
        let kept: [Stay<'_>; 1] = [&["refused_name: low(Wide)", "refused_name: low(int)"]];
        ends(tag, &files, ENGINE, &kept, (3, &["a.h", "m.cpp"]));
    }
}

/// A class that stays, with these members.
fn one_body(uses: &str) -> String {
    format!("class Fn {{\npublic:\n  int n = 2;\n{uses}}};\n")
}

/// STATED LIMIT, not wanted behaviour. The body of `LOW` is refused once, for
/// both functions of the class, and names what both find. No unit that moves is
/// around the errors, so all of it stays. `low(Wide)` could move: its caller
/// finds it through the argument.
#[test]
fn limit_all_that_the_uses_of_one_body_find_stays_for_a_class_that_stays() {
    let class = one_body(
        "  static int one(int n) { return LOW(n); }\n  static int two(Wide x) { return LOW(x); }\n",
    );
    let main = "int main() {
  return legacy::Fn::one(1) + legacy::Fn::two(legacy::Wide{2}) == 2 ? legacy::three() : 1;
}\n";
    let files = with_main(&[WIDE, LOW, &class, FREE].concat(), main);
    let kept: [Stay<'_>; 1] = [&["refused_name: low(Wide)", "refused_name: low(int)"]];
    ends("limit", &files, ENGINE, &kept, (2, &["a.h", "m.cpp"]));
}

/// Two readers read `f.inc` with other types and find other functions. Only the
/// functions that the rejected reader `m.cpp` finds stay: `k.cpp` is accepted.
#[test]
fn a_reader_that_is_accepted_keeps_nothing_back() {
    let low = "struct Wide { int w; };\nstruct Tall { int w; };
inline int low(int n) { return n; }\ninline int low(long n) { return n; }
inline int low(Wide x) { return x.w; }\ninline int low(Tall x) { return x.w; }\n";
    let class = one_body(
        "  static int one(ONE n) { return LOW(n); }\n  static int two(TWO n) { return LOW(n); }\n",
    );
    let shared = format!("#define LOW(n) (low(n) + 0)\nnamespace legacy {{\n{class}}}\n");
    let main = "#define ONE int\n#define TWO long\n#include \"f.inc\"\nint k();
int main() {
  return legacy::Fn::one(1) + legacy::Fn::two(2) + k() == 7 ? legacy::three() : 1;
}\n";
    let other = "#include \"a.h\"\n#define ONE Wide\n#define TWO Tall\n#include \"f.inc\"
int k() { return legacy::Fn::one(legacy::Wide{2}) + legacy::Fn::two(legacy::Tall{2}); }\n";
    let mut files = with_main(&[low, FREE].concat(), main);
    files.extend([("f.inc", shared), ("k.cpp", other.into())]);
    let kept: [Stay<'_>; 1] = [&["refused_name: low(int)", "refused_name: low(long)"]];
    ends("readers", &files, ENGINE, &kept, (5, &["a.h", "k.cpp", "m.cpp"]));
}

/// Read-only. No edit can write the names in these bodies, and nothing refuses
/// them: only the errors say what has to stay.
const ONLY: &str = "#pragma once
namespace legacy {
constexpr int only() { return 1; }
struct Only { int v = 1; int get() const { return v; } };
}
#define K() only()
#define TYPE() Only
";

/// Its path from the owned directory: the read-only one is beside that.
const ONLY_H: &str = "../dep/only.h";

/// Each rejected reader gives its own units to a stay. `m.cpp` has refused
/// names, `k.cpp` has an error in `W` that causes those in `g` and `h`. `W` is
/// tried with `wide`, and that `m.cpp` has errors after that does not make `g`
/// and `h` stay.
#[test]
fn each_rejected_reader_has_its_units_in_one_stay() {
    let mut files = several();
    let main = files.pop().unwrap().1.replace("int main() {", "int k();\nint main() {");
    let main = main.replace("all == 9", "all + k() == 11");
    let other = "#include \"only.h\"
namespace legacy {
struct W { using type = TYPE(); };
int g() { return W::type{}.v; }
int h() { W::type t; return t.get(); }
}
int k() { return legacy::g() + legacy::h(); }\n";
    files.extend([("m.cpp", main), (ONLY_H, ONLY.into()), ("k.cpp", other.into())]);
    let kept: [Stay<'_>; 3] = [
        OVERLOAD,
        &["diagnostic: W", "refused_name: wide(Wide)"],
        &["refused_name: n0(long)", "refused_name: n1(long)", "refused_name: n2(long)"],
    ];
    ends("cross", &files, ENGINE, &kept, (4, &["a.h", "k.cpp", "m.cpp"]));
}

/// A chain in each of two readers, of which each stay makes the next function
/// lose a name. In `m.cpp` the names are refused: each body has a use for
/// `Wide`, which finds another function. In `k.cpp` read-only macros write
/// them. `spare` could move.
fn two_chains() -> Files {
    let links = 0..4;
    let left = links.clone().map(|i| {
        let from = if i == 0 { "PUT(x)".to_owned() } else { format!("P{i}(x)") };
        format!(
            "inline int f{i}(long x) {{ return {from}; }}
inline int f{i}(Wide x) {{ return x.w; }}
inline int u{i}(Wide x) {{ return {from}; }}
#define P{next}(x) (f{i}(x) + 0)\n",
            next = i + 1
        )
    });
    let left: Vec<_> = left.collect();
    let main = "int k();
int main() { return legacy::f3(1) + legacy::u3(legacy::Wide{4}) + k() == 9 ? 3 : 1; }\n";
    let mut files = with_main(&[WIDE, PUT, &left.concat()].concat(), main);
    let uses: Vec<_> = links.clone().map(|i| format!("#define D{i}() g{i}()\n")).collect();
    let right = links.skip(1).map(|i| format!("int g{i}() {{ return D{}(); }}\n", i - 1));
    let right = right.collect::<Vec<_>>().concat();
    let other = format!(
        "#include \"only.h\"
namespace legacy {{\nint spare() {{ return 2; }}\nint g0() {{ return K(); }}\n{right}}}
int k() {{ return legacy::spare() + legacy::g3(); }}\n"
    );
    files.extend([(ONLY_H, [ONLY, &uses.concat()].concat()), ("k.cpp", other)]);
    files
}

/// The readers do not wait for each other, so the chains cost as much as the
/// longer one. With a budget of 11 the last judgment is not reached before both
/// are through, and `spare` moves. If the chains came one after the other, all
/// that `k.cpp` reads would stay.
///
/// WP-795 has to change this end: `Wide` stays with `put(Wide)`, and the four
/// functions `u0` to `u3` move. This moves 3 of 19 units.
#[test]
fn the_chains_of_two_readers_do_not_add_up() {
    let kept: [Stay<'_>; 8] = [
        OVERLOAD,
        &["diagnostic: g0()", "refused_name: f0(long)"],
        &["diagnostic: f0(Wide)"],
        &[
            "diagnostic: g1()",
            "refused_name: f1(long)",
            "refused_name: u0(Wide)",
            "refused_name: u1(Wide)",
        ],
        &["diagnostic: f1(Wide)"],
        &["diagnostic: g2()", "refused_name: f2(long)", "refused_name: u2(Wide)"],
        &["diagnostic: f2(Wide)"],
        &["diagnostic: g3()", "refused_name: f3(long)", "refused_name: u3(Wide)"],
    ];
    let files = two_chains();
    for budget in ["40", "11"] {
        let options = ["--judged-control", "--judge-rounds", budget];
        let changed: &[&str] = &["a.h", "k.cpp", "m.cpp"];
        ends(&format!("chains-{budget}"), &files, &options, &kept, (3, changed));
    }
}

/// With `low(int)` moved, the call in the class that stays finds another
/// function and still compiles. No image with that value is published: the
/// difference is at the refused name, and what it refers to stays.
#[test]
fn a_refused_name_that_finds_another_function_is_not_published() {
    let class = one_body(
        "  static int one(int n) { return LOW(n); }\n  static int two(Wide x) { return LOW(x); }\n",
    );
    let main = "int main() {
  return legacy::Fn::one(1) + legacy::Fn::two(legacy::Wide{2}) == 2 ? legacy::three() : 1;
}\n";
    let mut files = with_main(&[WIDE, LOW, &class, FREE].concat(), main);
    let apart = "#pragma once\ninline int low(long) { return 7; }\n";
    files[0].1 = files[0].1.replacen("#pragma once\n", apart, 1);
    let kept: [Stay<'_>; 1] = [&["refused_name: low(Wide)", "refused_name: low(int)"]];
    ends("another", &files, ENGINE, &kept, (2, &["a.h", "m.cpp"]));
}

/// The ordinary mode and the ladders have no such step.
#[test]
fn the_other_modes_do_without_the_step() {
    let gcc = both_gcc();
    for standard in STANDARDS {
        for mode in [LADDERS, ORDINARY] {
            for (tag, files) in [("holders", holders()), ("chains", two_chains())] {
                let ran = run(&format!("name-mode-{tag}"), &files, standard, mode, &gcc);
                assert_eq!(ran.stop(), "refusal_free", "{tag} {standard} {mode:?}");
                assert!(!ran.published(&files).is_empty(), "{tag} {standard} {mode:?}");
                assert!(!ran.out.contains("refused_name"), "{tag} {standard}: {}", ran.out);
            }
        }
    }
}

/// The refused name is not around the error, so no unit around an error was
/// tried with it. `W` has the next first error and still goes alone.
#[test]
fn the_first_error_after_a_refused_name_goes_alone() {
    let class = one_body(
        "  static int one(int n) { return LOW(n); }\n  static int two(Wide x) { return LOW(x); }\n",
    );
    let main = "#include \"only.h\"
namespace legacy {
struct W { using type = TYPE(); };
int g() { return W::type{}.v; }
int h() { W::type t; return t.get(); }
}
int main() {
  int all = legacy::Fn::one(1) + legacy::Fn::two(legacy::Wide{2}) + legacy::g() + legacy::h();
  return all == 4 ? legacy::three() : 1;
}\n";
    let mut files = with_main(&[WIDE, LOW, &class, FREE].concat(), main);
    files.push((ONLY_H, ONLY.into()));
    let kept: [Stay<'_>; 2] =
        [&["refused_name: low(Wide)", "refused_name: low(int)"], &["diagnostic: W"]];
    ends("after", &files, ENGINE, &kept, (4, &["a.h", "m.cpp"]));
}
