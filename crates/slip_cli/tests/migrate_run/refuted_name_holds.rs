//! WP-884 (`docs/wp/WP-884.md`): an entity stays, what it names moves, and the
//! judge refutes the name with nothing left to try. What the name was found to
//! name stays with it, and the other declarations of the files move
//! (`spec/migrate.md` §11.9, `spec/landed/migrate/WP-884.md`).
//!
//! Each program returns 0 from the sources and from the published image, with
//! Clang 19, GCC 14, and GCC 13 where it is installed. All go from `app` to
//! `lib`, which a read-only header has already.
use super::reach_holds::{End, Ran, run_between};
use super::wp463_ladders::{report, rows};
use super::wp636_stays::control;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];

/// The read-only header that every source includes.
const LIB: &str = "#pragma once
#define CAT0(a, b) a##b
#define CAT(a, b) CAT0(a, b)
#define SIZE_OF(T) sizeof(T)
namespace lib { struct Present {}; }
";

/// What stays here ends in the middle of an `#if`, so the block is not split and
/// no projection of the image is there to look a name up in. A name is then
/// looked up as if new text came before the marker of `program`, which has its
/// line in its name. That lookup is refused, and with it the respelling.
const UNSPLIT: &str = "#pragma once
namespace app {
#if 1
struct Tag {};
inline int hold() { return 0; }
#endif
inline int later() { return 0; }
}
";
const UNSPLIT_STAYS: &str = "stay app::hold()\nstay app::later()\n";
/// The policy holds the functions, and the class is in the block with them.
const IN_UNSPLIT: [&str; 3] = ["app::Tag", "app::hold()", "app::later()"];

/// The function that nothing holds.
const OTHER: &str = "namespace app { inline int other() { return 0; } }\n";
const KIND: &str = "namespace app { namespace tok { enum Kind { a, b }; } }\n";
/// The members of a class that name the enumeration twice: in the declaration of
/// a member, for which a respelling is offered, and in the argument of a macro
/// that a read-only header defines, for which none is.
const NAMES_KIND: &str = "  tok::Kind k = tok::a;
  int size() const { return SIZE_OF(tok::Kind) == sizeof(k) ? 0 : 1; }
";

fn table() -> String {
    format!("{KIND}namespace app {{ struct Table {{\n{NAMES_KIND}}}; }}\n{OTHER}")
}

/// `main.cpp` has `text`, then a variable with its line in its name, and returns
/// the sum of `value` and that variable, which is 0.
fn program(dep: &str, unsplit: bool, text: &str, value: &str) -> Vec<(&'static str, String)> {
    let include = if unsplit { "#include \"unsplit.h\"\n" } else { "" };
    let before = format!("#include \"dep/lib.h\"\n{include}{text}");
    let line = before.lines().count() + 1;
    let main = format!(
        "{before}int CAT(marker_, __LINE__);\nint main() {{ return {value} + marker_{line}; }}\n"
    );
    let mut files = vec![("dep/lib.h", format!("{LIB}{dep}")), ("main.cpp", main)];
    if unsplit {
        files.push(("unsplit.h", UNSPLIT.into()));
    }
    files
}

fn at(files: &[(&'static str, String)], tag: &str, policy: &str, standard: &str) -> Ran {
    let files: Vec<_> = files.iter().map(|(path, text)| (*path, text.as_str())).collect();
    run_between(["app", "lib"], &format!("wp884-{tag}"), &files, policy, standard)
}

/// The second plan is published, in which `stayers` stay and `other` moves. One
/// step held units, `held` alone, each with its reason, and no file.
fn holds(ran: &Ran, tag: &str, stayers: &[&str], held: &[[&str; 2]]) {
    let mut stayers = stayers.to_vec();
    stayers.sort_unstable();
    let end = End { stop: "refusal_free", stayers, movers: 1, plans: 2, judgments: 2 };
    assert_eq!(ran.end(), end, "{tag}: {}", ran.out);
    let [stay] = rows(control(&ran.summary), "stays") else { panic!("{tag}: {}", ran.out) };
    let units: Vec<_> = rows(stay, "units")
        .iter()
        .map(|unit| ["name", "reason"].map(|key| get_str(unit, key).unwrap()))
        .collect();
    assert_eq!(units, held, "{tag}");
    assert!(rows(stay, "files").is_empty(), "{tag}: {stay:?}");
    let patch = ran.patch();
    assert!(patch.contains("+namespace lib { inline int other()"), "{tag}: {patch}");
}

/// How many places the plan that was rejected refused a respelling for.
fn refused(ran: &Ran) -> Option<u64> {
    let [first] = rows(report(&ran.summary), "replans") else { panic!("{}", ran.out) };
    get_u64(get_field(first, "counts").unwrap(), "spell_rejected")
}

/// `more` and what the header without a split holds.
fn with_unsplit<'a>(more: &[&'a str]) -> Vec<&'a str> {
    [more, &IN_UNSPLIT].concat()
}

/// Shape 1. No candidate is offered for the argument, the image does not know
/// `tok` there, and the class around it stays.
#[test]
fn wp884_a_type_in_the_argument_of_a_macro_stays_with_the_class_that_names_it() {
    let files = program("", true, &table(), "app::Table().size() + app::other()");
    let policy = format!("stay app::Table\n{UNSPLIT_STAYS}");
    for standard in STANDARDS {
        let ran = at(&files, "argument", &policy, standard);
        let stayers = with_unsplit(&["app::Table", "app::tok::Kind"]);
        holds(&ran, standard, &stayers, &[["app::tok::Kind", "refuted_name"]]);
        assert_eq!(refused(&ran), Some(3), "{}", ran.out);
    }
}

/// The class of shape 2, outside the namespace that moves.
fn outside() -> String {
    format!("namespace {{ struct Rec {{\n{NAMES_KIND}}}; }}\n")
}

/// Shape 2. The directive through which the class finds the name is in a
/// read-only header, and no policy holds the class: it is not in `app`.
#[test]
fn wp884_a_type_stays_for_a_class_outside_the_namespace_that_names_it() {
    let directive = "namespace app {}\nusing namespace app;\n";
    let text = [KIND, OTHER, &outside()].concat();
    let files = program(directive, true, &text, "Rec().size() + app::other()");
    for standard in STANDARDS {
        let ran = at(&files, "outside", UNSPLIT_STAYS, standard);
        let stayers = with_unsplit(&["app::tok::Kind"]);
        holds(&ran, standard, &stayers, &[["app::tok::Kind", "refuted_name"]]);
        assert_eq!(refused(&ran), Some(3), "{}", ran.out);
    }
}

/// With the directive in the source itself nothing is refused: the image has a
/// directive for each of the two namespaces.
#[test]
fn wp884_a_written_directive_finds_the_type_that_moved() {
    let text = [KIND, OTHER, "using namespace app;\n", &outside()].concat();
    let files = program("", true, &text, "Rec().size() + app::other()");
    for standard in STANDARDS {
        let ran = at(&files, "directive", UNSPLIT_STAYS, standard);
        let stayers = IN_UNSPLIT.to_vec();
        let end = End { stop: "refusal_free", stayers, movers: 2, plans: 1, judgments: 1 };
        assert_eq!(ran.end(), end, "{standard}: {}", ran.out);
        let directives = "+using namespace app; using namespace ::lib;";
        assert!(ran.patch().contains(directives), "{}", ran.patch());
    }
}

/// Shape 3. The base class is named a second time as the qualifier of a call
/// that depends on the parameter.
#[test]
fn wp884_a_base_that_qualifies_a_dependent_call_stays_with_the_derived_class() {
    let text = format!(
        "namespace app {{ namespace targets {{
template <class T> struct Base : T {{ int align() const {{ return 4; }} }};
template <class T> struct Darwin : Base<T> {{
  int align() const {{ return Base<T>::align(); }}
}};
}} }}
{OTHER}"
    );
    let value = "app::targets::Darwin<lib::Present>().align() - 4 + app::other()";
    let files = program("", true, &text, value);
    let policy = format!("stay app::targets::Darwin\n{UNSPLIT_STAYS}");
    for standard in STANDARDS {
        let ran = at(&files, "dependent", &policy, standard);
        let stayers = with_unsplit(&["app::targets::Base", "app::targets::Darwin"]);
        holds(&ran, standard, &stayers, &[["app::targets::Base", "refuted_name"]]);
        assert_eq!(refused(&ran), Some(2), "{}", ran.out);
    }
}

/// The destination has an enumeration of that name, so every image in which it
/// moves is refuted. The error names it, and it stays as before for that: no
/// refused name is asked.
#[test]
fn wp884_a_type_with_a_namesake_in_the_destination_stays_for_its_own_error() {
    let namesake = "namespace lib { namespace tok { enum Kind { x }; } }\n";
    let files = program(namesake, true, &table(), "app::Table().size() + app::other()");
    let policy = format!("stay app::Table\n{UNSPLIT_STAYS}");
    for standard in STANDARDS {
        let ran = at(&files, "namesake", &policy, standard);
        let stayers = with_unsplit(&["app::Table", "app::tok::Kind"]);
        holds(&ran, standard, &stayers, &[["app::tok::Kind", "diagnostic"]]);
    }
}

/// The respelled call builds and finds the overload that the destination has.
/// The judge refutes both spellings (`denotes_other`), with no error in the
/// image, and the function stays with the class that calls it.
#[test]
fn wp884_a_function_with_an_overload_in_the_destination_stays_with_its_caller() {
    let overload = "namespace lib { inline int digit(char) { return 1; } }\n";
    let text = format!(
        "namespace app {{ inline int digit(unsigned char) {{ return 2; }} }}
namespace app {{ struct Use {{ int f(char c) {{ return digit(c); }} }}; }}
{OTHER}"
    );
    let files = program(overload, false, &text, "app::Use().f('1') - 2 + app::other()");
    for standard in STANDARDS {
        let ran = at(&files, "overload", "stay app::Use\n", standard);
        let function = "app::digit(unsigned char)";
        holds(&ran, standard, &["app::Use", function], &[[function, "refuted_name"]]);
        assert!(!ran.patch().contains("::digit"), "{}", ran.patch());
    }
}

/// Two readers of a header that has the two entities, each with a function of
/// its own, and a function of another header. All of these stayed for the one
/// name before.
#[test]
fn wp884_what_the_readers_of_the_name_have_beside_it_moves() {
    let own = format!(
        "#pragma once\n#include \"dep/lib.h\"\n#include \"unsplit.h\"\n#include \"extra.h\"\n\
         {KIND}namespace app {{ struct Table {{\n{NAMES_KIND}}}; }}\n"
    );
    let line = own.lines().count() + 1;
    let own = format!("{own}inline int CAT(marker_, __LINE__);\n");
    let a = "#include \"own.h\"\nnamespace app { int local() { return 0; } }\n\
             int a() { return app::Table().size() + app::local(); }\n";
    let main = format!(
        "#include \"own.h\"\nint a();\nnamespace app {{ int mine() {{ return 0; }} }}\n\
         int main() {{ return a() + app::other() + app::mine() + marker_{line}; }}\n"
    );
    let files = [
        ("dep/lib.h", LIB.into()),
        ("unsplit.h", UNSPLIT.into()),
        ("extra.h", format!("#pragma once\n{OTHER}")),
        ("own.h", own),
        ("a.cpp", a.into()),
        ("main.cpp", main),
    ];
    let policy = format!("stay app::Table\n{UNSPLIT_STAYS}");
    for standard in STANDARDS {
        let ran = at(&files, "readers", &policy, standard);
        let mut stayers = with_unsplit(&["app::Table", "app::tok::Kind"]);
        stayers.sort_unstable();
        let end = End { stop: "refusal_free", stayers, movers: 3, plans: 2, judgments: 2 };
        assert_eq!(ran.end(), end, "{standard}: {}", ran.out);
    }
}

/// `links` classes and a last one. Each names the next in the argument of the
/// macro, and a policy holds the first. `far` is in a header of its own.
fn chain(links: usize) -> (Vec<(&'static str, String)>, String) {
    let class = |i, members: &str| {
        format!("namespace app {{ namespace tok {{ struct S{i} {{ {members} }}; }} }}\n")
    };
    let mut text = format!("#include \"far.h\"\n{}", class(links, "int v = 0;"));
    for i in (0..links).rev() {
        let next = format!("tok::S{}", i + 1);
        let size = format!("return SIZE_OF({next}) == sizeof(m) ? 0 : 1;");
        text += &class(i, &format!("{next} m; int size() const {{ {size} }}"));
    }
    text += OTHER;
    let value = "app::tok::S0().size() + app::far() + app::other()";
    let mut files = program("", true, &text, value);
    files
        .push(("far.h", "#pragma once\nnamespace app { inline int far() { return 0; } }\n".into()));
    (files, format!("stay app::tok::S0\n{UNSPLIT_STAYS}"))
}

/// Each class that stays is the namer of the next one, so each link costs a plan
/// and a judgment. Nothing else stays.
#[test]
fn wp884_a_chain_of_names_costs_a_plan_for_each_link() {
    let (files, policy) = chain(3);
    for standard in STANDARDS {
        let ran = at(&files, "chain", &policy, standard);
        let mut stayers =
            with_unsplit(&["app::tok::S0", "app::tok::S1", "app::tok::S2", "app::tok::S3"]);
        stayers.sort_unstable();
        let end = End { stop: "refusal_free", stayers, movers: 2, plans: 4, judgments: 4 };
        assert_eq!(ran.end(), end, "{standard}: {}", ran.out);
    }
}

/// Not cured: the budget of 40 judgments ends a chain of 39 links as it ends
/// each chain of WP-636. All that the reader reads stays then, also `far`, which
/// moved while the first refuted name held the whole of `main.cpp`.
#[test]
fn wp884_known_limit_a_chain_longer_than_the_budget_holds_all_that_its_reader_reads() {
    for (links, stop, movers) in [(38, "refusal_free", 2), (39, "base_verified", 0)] {
        let (files, policy) = chain(links);
        let ran = at(&files, &format!("chain-{links}"), &policy, "c++17");
        let end = ran.end();
        assert_eq!((end.stop, end.movers), (stop, movers), "{links}: {}", ran.out);
    }
}
