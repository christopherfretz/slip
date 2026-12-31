//! WP-884 (`docs/wp/WP-884.md`): an entity stays, what it names moves, and the
//! judge refutes the name with nothing left to try. What the name was found to
//! name stays with it, and the other declarations of the files move
//! (`spec/migrate.md` §11.9, `spec/landed/migrate/WP-884.md`).
//!
//! WP-885 (`docs/wp/WP-885.md`): in the argument of a macro and at the qualifier
//! of a dependent name the full path is left to try, so the entity moves
//! (`spec/landed/migrate/WP-885.md`). The holds of WP-884 are tested where that
//! path is refuted or not offered.
//!
//! Each program returns 0 from the sources and from the published image, with
//! Clang 19, GCC 14, and GCC 13 where it is installed. All go from `app` to
//! `lib`, which a read-only header has already.
use super::emitted_images::{clang, gccs};
use super::judged_runs::{End, JUDGED, Ran, run_as, run_between, run_with};
use super::wp463_ladders::{report, rows};
use super::wp636_stays::control;
use super::*;
use slip_model::edits::tiers;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];

/// The read-only header that every source includes.
const LIB: &str = "#pragma once
#define CAT0(a, b) a##b
#define CAT(a, b) CAT0(a, b)
#define SIZE_OF(T) sizeof(T)
#define PASSED(T) SIZE_OF(T)
#define TWICE(T) (sizeof(T) + alignof(T) - alignof(T))
#define NAMED(T) (#T[0] ? sizeof(T) : 0)
#define PASTED(T) (sizeof(T) + 0 * sizeof(x_##T))
#define MEMBER_OF(T) sizeof(lib::Present T::*)
namespace x_tok { struct Kind {}; }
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
/// a member, and in the argument of a macro that a read-only header defines.
const NAMES_KIND: &str = "  tok::Kind k = tok::a;
  int size() const { return SIZE_OF(tok::Kind) == sizeof(k) ? 0 : 1; }
";

/// `text` with a class for the enumeration, and an argument for which the path that
/// is offered is wrong: `lib::Present ::lib::tok::Kind::*` is one name.
fn joined(text: &str) -> String {
    let mut text = text.to_owned();
    for (old, new) in [
        ("enum Kind { a, b };", "struct Kind { int a = 0; };"),
        ("tok::Kind k = tok::a;", "tok::Kind k;"),
        ("SIZE_OF(tok::Kind) == sizeof(k)", "MEMBER_OF(tok::Kind) == sizeof(int lib::Present::*)"),
    ] {
        assert!(text.contains(old), "{old}: {text}");
        text = text.replace(old, new);
    }
    text
}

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

/// Shape 1, and the path that is offered is refuted. The class around the name
/// stays, and so does the type.
#[test]
fn wp884_a_type_in_the_argument_of_a_macro_stays_with_the_class_that_names_it() {
    let _back_out = one_pass::back_out_by_compiler();
    let files = program("", true, &joined(&table()), "app::Table().size() + app::other()");
    let policy = format!("stay app::Table\n{UNSPLIT_STAYS}");
    for standard in STANDARDS {
        let ran = at(&files, "argument", &policy, standard);
        let stayers = with_unsplit(&["app::Table", "app::tok::Kind"]);
        holds(&ran, standard, &stayers, &[["app::tok::Kind", "refuted_name"]]);
        assert_eq!(refused(&ran), Some(2), "{}", ran.out);
        assert!(offered(&ran, tiers::T1), "{}", ran.out);
    }
}

/// Whether a claim of the first plan about `main.cpp` notes an offer of WP-885, at
/// the argument of a macro (`T1`) or at a name of the file (`T0`).
fn offered(ran: &Ran, tier: u64) -> bool {
    let note = slip_model::edits::OFFERED_NOTE.to_vec();
    claims(ran).iter().any(|c| c.tiers == tier && c.notes.contains(&note))
}

/// The same with a variable `lib::tok::Kind`. A program may declare both, and the
/// name finds the variable. Here the lookup has an answer, so the path is written
/// without an offer, and the image is refuted.
#[test]
fn wp884_a_type_stays_whose_path_finds_a_variable_of_the_destination() {
    let _back_out = one_pass::back_out_by_compiler();
    let taken = "namespace lib { namespace tok { inline int Kind = 0; } }\n";
    let files = program(taken, true, &table(), "app::Table().size() + app::other()");
    let policy = format!("stay app::Table\n{UNSPLIT_STAYS}");
    for standard in STANDARDS {
        let ran = at(&files, "variable", &policy, standard);
        let stayers = with_unsplit(&["app::Table", "app::tok::Kind"]);
        holds(&ran, standard, &stayers, &[["app::tok::Kind", "refuted_name"]]);
        assert!(!offered(&ran, tiers::T1), "{}", ran.out);
    }
}

/// The class of shape 2, outside the namespace that moves.
fn outside() -> String {
    format!("namespace {{ struct Rec {{\n{NAMES_KIND}}}; }}\n")
}

const DIRECTIVE: &str = "namespace app {}\nusing namespace app;\n";

/// Shape 2, and the path that is offered is refuted. The directive through which the class
/// finds the name is in a read-only header, and no policy holds the class: it is
/// not in `app`.
#[test]
fn wp884_a_type_stays_for_a_class_outside_the_namespace_that_names_it() {
    let _back_out = one_pass::back_out_by_compiler();
    let text = joined(&[KIND, OTHER, &outside()].concat());
    let files = program(DIRECTIVE, true, &text, "Rec().size() + app::other()");
    for standard in STANDARDS {
        let ran = at(&files, "outside", UNSPLIT_STAYS, standard);
        let stayers = with_unsplit(&["app::tok::Kind"]);
        holds(&ran, standard, &stayers, &[["app::tok::Kind", "refuted_name"]]);
        assert_eq!(refused(&ran), Some(2), "{}", ran.out);
        assert!(offered(&ran, tiers::T1), "{}", ran.out);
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

/// The class template `Darwin` with `body`, and its base, whose members are all 4.
fn derived(body: &str) -> String {
    format!(
        "namespace app {{ namespace targets {{
template <class T> struct Base : T {{
  using type = int; static constexpr int value = 4; int v = 4;
  Base() = default; explicit Base(int x) : v(x) {{}}
  int align() const {{ return 4; }} static int count() {{ return 4; }}
  template <class U> int as() const {{ return 4; }}
}};
template <class T> struct Darwin : Base<T> {{
  {body}
}};
}} }}
{OTHER}"
    )
}
const F_IS_4: &str = "app::targets::Darwin<lib::Present>().f() - 4 + app::other()";
const DARWIN_STAYS: &str = "stay app::targets::Darwin\n";

/// Shape 3, where an instantiation can look the qualifier up again in the class of
/// the object, `this->Base<T>::align()` or `x.Base<T>::align()`. No path is offered,
/// and the base class stays with the derived one.
#[test]
fn wp884_a_base_that_qualifies_a_dependent_call_stays_with_the_derived_class() {
    let _back_out = one_pass::back_out_by_compiler();
    let object = "template <class X> int g(X x) const { return x.Base<T>::align(); }
  int f() const { return g(*this); }";
    let policy = format!("{DARWIN_STAYS}{UNSPLIT_STAYS}");
    for (tag, body) in
        [("this", "int f() const { return this->Base<T>::align(); }"), ("object", object)]
    {
        let files = program("", true, &derived(body), F_IS_4);
        for standard in STANDARDS {
            let ran = at(&files, &format!("dependent-{tag}"), &policy, standard);
            let stayers = with_unsplit(&["app::targets::Base", "app::targets::Darwin"]);
            holds(&ran, standard, &stayers, &[["app::targets::Base", "refuted_name"]]);
            assert_eq!(refused(&ran), Some(2), "{}", ran.out);
        }
    }
}

/// Shape 3 with a template of that name in the destination. The error names the
/// base class, and it stays with the derived one.
#[test]
fn wp884_a_base_with_a_namesake_in_the_destination_stays_for_its_own_error() {
    let _back_out = one_pass::back_out_by_compiler();
    let namesake = "namespace lib { namespace targets {
template <class T> struct Base { int align() const { return 9; } };
} }
";
    let text = derived("int f() const { return Base<T>::align(); }");
    let files = program(namesake, true, &text, F_IS_4);
    let policy = format!("{DARWIN_STAYS}{UNSPLIT_STAYS}");
    for standard in STANDARDS {
        let ran = at(&files, "dependent-namesake", &policy, standard);
        let stayers = with_unsplit(&["app::targets::Base", "app::targets::Darwin"]);
        holds(&ran, standard, &stayers, &[["app::targets::Base", "diagnostic"]]);
    }
}

/// The destination has an enumeration of that name, so every image in which it
/// moves is refuted. The error names it, and it stays as before for that: no
/// refused name is asked.
#[test]
fn wp884_a_type_with_a_namesake_in_the_destination_stays_for_its_own_error() {
    let _back_out = one_pass::back_out_by_compiler();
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
    let _back_out = one_pass::back_out_by_compiler();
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
/// its own, and a function of another header.
fn two_readers() -> [(&'static str, String); 6] {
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
    [
        ("dep/lib.h", LIB.into()),
        ("unsplit.h", UNSPLIT.into()),
        ("extra.h", format!("#pragma once\n{OTHER}")),
        ("own.h", own),
        ("a.cpp", a.into()),
        ("main.cpp", main),
    ]
}

/// The type stays, because the path that is offered is refuted, and the 3 functions
/// move.
#[test]
fn wp884_what_the_readers_of_the_name_have_beside_it_moves() {
    let _back_out = one_pass::back_out_by_compiler();
    let mut files = two_readers();
    files[3].1 = joined(&files[3].1);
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
/// macro, and a policy holds the first. `far` is in a header of its own. With
/// `comment` each name has a comment in it, and no path is offered for it.
fn chain(links: usize, comment: &str) -> (Vec<(&'static str, String)>, String) {
    let class = |i, members: &str| {
        format!("namespace app {{ namespace tok {{ struct S{i} {{ {members} }}; }} }}\n")
    };
    let mut text = format!("#include \"far.h\"\n{}", class(links, "int v = 0;"));
    for i in (0..links).rev() {
        let next = format!("tok::{comment}S{}", i + 1);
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
    let _back_out = one_pass::back_out_by_compiler();
    let (files, policy) = chain(3, "/**/");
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
    let _back_out = one_pass::back_out_by_compiler();
    for (links, stop, movers) in [(38, "refusal_free", 2), (39, "base_verified", 0)] {
        let (files, policy) = chain(links, "/**/");
        let ran = at(&files, &format!("chain-{links}"), &policy, "c++17");
        let end = ran.end();
        assert_eq!((end.stop, end.movers), (stop, movers), "{links}: {}", ran.out);
    }
}

/// The first plan is published. `stayers` stay by the policy, `movers` move, and
/// no step held anything.
fn moves(ran: &Ran, tag: &str, stayers: &[&str], movers: u64) {
    let mut stayers = stayers.to_vec();
    stayers.sort_unstable();
    let end = End { stop: "refusal_free", stayers, movers, plans: 1, judgments: 1 };
    assert_eq!(ran.end(), end, "{tag}: {}", ran.out);
    assert!(rows(control(&ran.summary), "stays").is_empty(), "{tag}: {}", ran.out);
}

/// What the judge found at the name in `text`, which is in `main.cpp` once, how
/// many texts are offered there, and whether the claim of the first plan notes that
/// the lookup had no answer. `text` has a `^` before the name.
fn place(ran: &Ran, files: &[(&'static str, String)], text: &str) -> (String, u64, bool) {
    let before = text.find('^').unwrap() as u64;
    let text = &text.replace('^', "");
    let main = &files.iter().find(|f| f.0 == "main.cpp").unwrap().1;
    let [lo] = main.match_indices(text).map(|(at, _)| at as u64 + before).collect::<Vec<_>>()[..]
    else {
        panic!("{text}: {main}")
    };
    let sites = rows(report(&ran.summary), "sites");
    let here = |s: &&Value| {
        get_u64(s, "lo") == Some(lo) && get_str(s, "path").unwrap().ends_with("main.cpp")
    };
    let [site] = sites.iter().filter(here).collect::<Vec<_>>()[..] else {
        panic!("{text}: {sites:?}")
    };
    assert!(rows(site, "refutations").is_empty(), "{site:?}");
    let note = slip_model::edits::OFFERED_NOTE.to_vec();
    let noted = claims(ran).iter().any(|c| c.lo == lo && c.notes.contains(&note));
    (get_str(site, "comparison").unwrap().into(), get_u64(site, "candidates").unwrap(), noted)
}

/// The claims of the only reader about `main.cpp`, in the first plan.
fn claims(ran: &Ran) -> Vec<slip_model::edits::Claim> {
    let plan = Digest::from_hex(get_str(&ran.summary, "plan").unwrap()).unwrap();
    let [unit] = rows(&ran.summary, "units") else { panic!("{:?}", ran.summary) };
    let observer = Digest::from_hex(get_str(unit, "observer").unwrap()).unwrap();
    let store = Store::open(&ran.root.join("store"), Access::Shared).unwrap();
    let bytes = store.read_shard(&plan, Phase::Map, 1, &observer).unwrap().unwrap();
    let edits = slip_model::Shard::from_bytes(&bytes).unwrap().edits.unwrap();
    let main = |file: u64| edits.files[file as usize].path.ends_with(b"main.cpp");
    edits.claims.iter().filter(|c| main(c.file)).cloned().collect()
}

/// Shape 1. The argument gets the full path, and only the class of the policy
/// stays. A second macro that gets the argument from the first, and one that uses
/// it twice, find the same type at each place. With `#` the offer is that of
/// WP-513 as before.
#[test]
fn wp885_a_type_in_the_argument_of_a_macro_moves() {
    let policy = format!("stay app::Table\n{UNSPLIT_STAYS}");
    for name in ["SIZE_OF", "PASSED", "TWICE", "NAMED"] {
        let text = table().replace("SIZE_OF", name);
        let files = program("", true, &text, "app::Table().size() + app::other()");
        for standard in STANDARDS {
            let ran = at(&files, &format!("moves-{name}"), &policy, standard);
            moves(&ran, name, &with_unsplit(&["app::Table"]), 2);
            let patch = ran.patch();
            assert!(patch.contains(&format!("{name}(::lib::tok::Kind)")), "{patch}");
            assert_eq!(
                place(&ran, &files, "(^tok::Kind)"),
                ("confirmed".into(), 1, true),
                "{name}"
            );
        }
    }
}

/// Shape 2, in an unnamed namespace that no policy names.
#[test]
fn wp885_a_type_moves_for_a_class_outside_the_namespace_that_names_it() {
    let text = [KIND, OTHER, &outside()].concat();
    let files = program(DIRECTIVE, true, &text, "Rec().size() + app::other()");
    for standard in STANDARDS {
        let ran = at(&files, "moves-outside", UNSPLIT_STAYS, standard);
        moves(&ran, standard, &IN_UNSPLIT, 2);
        assert!(ran.patch().contains("SIZE_OF(::lib::tok::Kind)"), "{}", ran.patch());
    }
}

/// No path is offered for an argument that is pasted, for one with a comment in
/// the name, where the path has an inline namespace that the name leaves out, or
/// where the lookup is refused for the structure of the image. In the last program
/// a macro in the text of the namespace is defined anew at the end of the source,
/// and nothing there has a line in it. The type stays.
#[test]
fn wp885_an_argument_that_cannot_be_written_anew_holds_the_type() {
    let _back_out = one_pass::back_out_by_compiler();
    let inline = table().replace("namespace tok {", "inline namespace v1 { namespace tok {");
    let inline = inline.replace("b }; } }", "b }; } } }");
    for (tag, text) in [
        ("pasted", table().replace("SIZE_OF", "PASTED")),
        ("comment", table().replace("SIZE_OF(tok::", "SIZE_OF(tok::/**/")),
        ("inline", inline),
        ("structure", format!("#define FIRST a\n{}", table().replace("{ a,", "{ FIRST,"))),
    ] {
        let mut files = program("", true, &text, "app::Table().size() + app::other()");
        if tag == "structure" {
            let main = &mut files.iter_mut().find(|f| f.0 == "main.cpp").unwrap().1;
            let line = main.lines().position(|l| l.contains("__LINE__")).unwrap() + 1;
            let end = format!("int marker_{line};\n#undef FIRST\n#define FIRST c");
            *main = main.replace("int CAT(marker_, __LINE__);", &end);
        }
        let policy = format!("stay app::Table\n{UNSPLIT_STAYS}");
        for standard in STANDARDS {
            let ran = at(&files, &format!("no-offer-{tag}"), &policy, standard);
            let stayers = with_unsplit(&["app::Table", "app::tok::Kind"]);
            holds(&ran, tag, &stayers, &[["app::tok::Kind", "refuted_name"]]);
        }
    }
}

/// Shape 3, at each kind of name that the base class qualifies. The base moves and
/// the qualifier is written with its path. The judge finds the base there.
#[test]
fn wp885_a_base_that_qualifies_a_dependent_name_moves() {
    let policy = format!("{DARWIN_STAYS}{UNSPLIT_STAYS}");
    for (tag, body, written) in [
        ("function", "int f() const { return Base<T>::align(); }", "return lib::targets::Base<T>"),
        ("static", "int f() const { return Base<T>::count(); }", "return lib::targets::Base<T>"),
        ("value", "int f() const { return Base<T>::value; }", "return lib::targets::Base<T>"),
        ("type", "int f() const { return typename Base<T>::type(4); }", "typename lib::targets::"),
        ("template", "int f() const { return Base<T>::template as<int>(); }", "return lib::"),
        ("address", "int f() const { return (&Base<T>::count)(); }", "(&lib::targets::Base<T>"),
        ("using", "using Base<T>::align; int f() const { return align(); }", "using lib::targets"),
        ("alias", "int f() const { return Alias<T>::align(); }", "return lib::targets::Alias<T>"),
        ("argument", "int f() const { return SIZE_OF(typename Base<T>::type); }", "::lib::targets"),
    ] {
        let mut text = derived(body);
        if tag == "alias" {
            let alias = "template <class T> using Alias = Base<T>;";
            let darwin = "template <class T> struct Darwin";
            text = text.replace(darwin, &format!("{alias}\n{darwin}"));
        }
        let files = program("", true, &text, F_IS_4);
        for standard in STANDARDS {
            let ran = at(&files, &format!("moves-{tag}"), &policy, standard);
            let movers = if tag == "alias" { 3 } else { 2 };
            moves(&ran, tag, &with_unsplit(&["app::targets::Darwin"]), movers);
            assert!(ran.patch().contains(written), "{tag}: {}", ran.patch());
        }
    }
}

/// A derived class that inherits the constructors names its base as a qualifier
/// too. The path is written there, and the constructor sets the value.
#[test]
fn wp885_a_base_moves_whose_constructors_are_inherited() {
    let text = derived("using Base<T>::Base; int f() const { return this->v; }");
    let value = "app::targets::Darwin<lib::Present>(7).f() - 7 + app::other()";
    let files = program("", true, &text, value);
    let policy = format!("{DARWIN_STAYS}{UNSPLIT_STAYS}");
    for standard in STANDARDS {
        let ran = at(&files, "inheriting", &policy, standard);
        moves(&ran, standard, &with_unsplit(&["app::targets::Darwin"]), 2);
        assert!(ran.patch().contains("using lib::targets::Base<T>::Base;"), "{}", ran.patch());
        assert_eq!(place(&ran, &files, "using ^Base<T>::Base;"), ("confirmed".into(), 2, true));
    }
}

/// The shape of LLVM's `Targets/OSTargets.h`: a template that stays calls two
/// functions of the base that moves, and two classes that move are its arguments.
#[test]
fn wp885_a_target_template_that_stays_names_the_base_that_moves() {
    let text = format!(
        "namespace app {{ namespace targets {{
template <class T> struct OS : T {{
  int align() const {{ return 4; }}
  int defs() const {{ return 1; }}
}};
template <class T> struct Darwin : OS<T> {{
  int align() const {{ return OS<T>::align(); }}
  int both() const {{ return this->defs() + OS<T>::align(); }}
}};
struct Arm {{}};
struct X86 {{}};
}} }}
{OTHER}"
    );
    let value = "app::targets::Darwin<app::targets::Arm>().both() - 5
      + app::targets::Darwin<app::targets::X86>().align() - 4 + app::other()";
    let files = program("", true, &text, value);
    let policy = format!("{DARWIN_STAYS}{UNSPLIT_STAYS}");
    for standard in STANDARDS {
        let ran = at(&files, "measured", &policy, standard);
        moves(&ran, standard, &with_unsplit(&["app::targets::Darwin"]), 4);
        let patch = ran.patch();
        for call in ["return lib::targets::OS<T>::align()", "defs() + lib::targets::OS<T>::align()"]
        {
            assert!(patch.contains(call), "{call}: {patch}");
        }
        for call in ["return ^OS<T>::align()", "+ ^OS<T>::align()"] {
            assert_eq!(place(&ran, &files, call), ("confirmed".into(), 2, true), "{call}");
        }
    }
}

/// The unrooted path finds a template that stays below the old namespace and
/// returns another value. The judge refutes it, and the rooted path is written.
#[test]
fn wp885_a_namesake_that_stays_does_not_take_the_path() {
    let text = format!(
        "namespace app {{ namespace targets {{
template <class T> struct Base : T {{ static int count() {{ return 4; }} }};
}} }}
namespace app {{ namespace lib {{ namespace targets {{
template <class T> struct Base {{ static int count() {{ return 9; }} }};
}} }} }}
namespace app {{ namespace targets {{
template <class T> struct Darwin : Base<T> {{ int f() const {{ return Base<T>::count(); }} }};
}} }}
{OTHER}"
    );
    let files = program("", true, &text, F_IS_4);
    let policy = format!("{DARWIN_STAYS}stay app::lib::targets::Base\n{UNSPLIT_STAYS}");
    for standard in STANDARDS {
        let ran = at(&files, "shadowed", &policy, standard);
        let mut stayers = with_unsplit(&["app::lib::targets::Base", "app::targets::Darwin"]);
        stayers.sort_unstable();
        let end = End { stop: "refusal_free", stayers, movers: 2, plans: 1, judgments: 2 };
        assert_eq!(ran.end(), end, "{standard}: {}", ran.out);
        assert!(ran.patch().contains("return ::lib::targets::Base<T>::count()"), "{}", ran.patch());
    }
}

/// Two readers of one header write the same path, and everything moves that the
/// policy does not hold.
#[test]
fn wp885_a_type_in_an_argument_that_two_readers_have_moves() {
    let files = two_readers();
    let policy = format!("stay app::Table\n{UNSPLIT_STAYS}");
    for standard in STANDARDS {
        let ran = at(&files, "moves-readers", &policy, standard);
        moves(&ran, standard, &with_unsplit(&["app::Table"]), 4);
    }
}

/// Without a comment in the names a chain costs one plan, whatever its length.
#[test]
fn wp885_a_chain_of_names_costs_one_plan() {
    let (files, policy) = chain(39, "");
    let ran = at(&files, "moves-chain", &policy, "c++17");
    moves(&ran, "chain", &with_unsplit(&["app::tok::S0"]), 41);
}

/// Not cured, and no path is offered here. The template that stays calls a function
/// that moves without a qualifier, and an argument that depends on the parameter.
/// Where the class of the argument moves too, each instantiation finds the function
/// through it, and the call is left as written. For `int` nothing finds it. The
/// planner has no claim at the call, so no name says what to hold, and the whole
/// file stays.
#[test]
fn wp885_known_limit_an_unqualified_dependent_call_has_no_claim() {
    let _back_out = one_pass::back_out_by_compiler();
    let text = |functions: &str| {
        format!(
            "namespace app {{ namespace targets {{
struct Arm {{}};
struct X86 {{}};
{functions}
template <class T> struct Darwin {{ int d() const {{ return defines(T()); }} }};
}} }}
{OTHER}"
        )
    };
    let overloads = "inline int defines(Arm) { return 1; } inline int defines(X86) { return 2; }";
    let both = "app::targets::Darwin<app::targets::Arm>().d() - 1
      + app::targets::Darwin<app::targets::X86>().d() - 2 + app::other()";
    let template = "template <class T> int defines(T) { return 1; }";
    let with_int = "app::targets::Darwin<app::targets::Arm>().d() - 1
      + app::targets::Darwin<int>().d() - 1 + app::other()";
    let policy = format!("{DARWIN_STAYS}{UNSPLIT_STAYS}");
    for standard in STANDARDS {
        let files = program("", true, &text(overloads), both);
        let ran = at(&files, "defines", &policy, standard);
        moves(&ran, standard, &with_unsplit(&["app::targets::Darwin"]), 5);
        assert!(ran.patch().contains("return defines(T());"), "{}", ran.patch());
        let main = &files.iter().find(|f| f.0 == "main.cpp").unwrap().1;
        let call = main.find("defines(T())").unwrap() as u64;
        assert!(!claims(&ran).iter().any(|c| (c.lo..c.hi).contains(&call)), "{standard}");

        let files = program("", true, &text(template), with_int);
        let ran = at(&files, "defines-int", &policy, standard);
        let end = ran.end();
        assert_eq!((end.stop, end.movers, end.plans), ("base_verified", 0, 2), "{}", ran.out);
    }
}

/// The path of an argument is for the judged engine alone, and so is the note.
/// With the ladders the type stays as before. The path at a qualifier is written
/// in both modes.
#[test]
fn wp885_only_the_judged_engine_offers_the_path_of_an_argument() {
    let ladders = ["--site-ladders", "--judge-rounds", "40"];
    let call = derived("int f() const { return Base<T>::align(); }");
    for (tag, text, value, stay, path) in [
        ("argument", table(), "app::Table().size() + app::other()", "stay app::Table\n", ""),
        ("qualifier", call, F_IS_4, DARWIN_STAYS, "lib::targets::Base<T>::align()"),
    ] {
        let files = program("", true, &text, value);
        let texts: Vec<_> = files.iter().map(|(path, text)| (*path, text.as_str())).collect();
        let policy = format!("{stay}{UNSPLIT_STAYS}");
        for mode in [&JUDGED[..], &ladders] {
            let at = format!("wp885-mode-{tag}");
            let ran = run_with(["app", "lib"], &at, &texts, &policy, mode, "c++17");
            assert_eq!(get_str(&ran.summary, "stop_reason"), Some("refusal_free"), "{}", ran.out);
            let (judged, patch) = (mode == JUDGED, ran.patch());
            let tier = if tag == "argument" { tiers::T1 } else { tiers::T0 };
            assert_eq!(offered(&ran, tier), judged, "{tag} {mode:?}");
            if tag == "argument" {
                assert_eq!(patch.contains("lib::tok::Kind"), judged, "{mode:?}: {patch}");
            } else {
                assert!(patch.contains(path), "{mode:?}: {patch}");
            }
            assert!(patch.contains("+namespace lib { inline int other()"), "{mode:?}: {patch}");
        }
    }
}

/// A class with a virtual function that moves, and the class of a policy that names
/// it where the path is offered: as the qualifier of a dependent name, and in the
/// argument of a macro. Each with its value, the class that stays and the place as it
/// is written in the image.
const POLYMORPHIC: [[&str; 5]; 2] = [
    [
        "qualifier",
        "namespace app { namespace targets {
template <class T> struct Base { static int c() { return 4; } virtual int v() const { return 1; } };
template <class T> struct Darwin : Base<T> {
  int f() const { return Base<T>::c(); }
};
} }
",
        F_IS_4,
        "app::targets::Darwin",
        "return lib::targets::Base<T>::c();",
    ],
    [
        "argument",
        "namespace app { namespace targets { struct Poly { virtual int v() const { return 4; } }; } }
namespace app { struct Table { int size() const { return SIZE_OF(targets::Poly) == sizeof(void*) ? 4 : 1; } }; }
",
        "app::Table().size() + app::targets::Poly().v() - 8 + app::other()",
        "app::Table",
        "SIZE_OF(::lib::targets::Poly)",
    ],
];

/// The run of a program as in [`POLYMORPHIC`] whose command names `compiler`.
fn run_by([tag, text, value, stays, _]: [&str; 5], compiler: &Path, standard: &str) -> Ran {
    let files = program("", true, &format!("{text}{OTHER}"), value);
    let files: Vec<_> = files.iter().map(|(path, text)| (*path, text.as_str())).collect();
    let policy = format!("stay {stays}\n{UNSPLIT_STAYS}");
    let word = compiler.file_name().unwrap().to_str().unwrap();
    let tag = format!("wp885-by-{tag}-{word}");
    run_as(compiler, ["app", "lib"], &tag, &files, &policy, &JUDGED, standard)
}

/// The comparison of the compiled programs has to name the type descriptor of a class
/// with a virtual function. It does for each g++ and for a clang that its word gives
/// the version of, so the class moves and only the class of the policy stays.
#[test]
fn wp885_a_class_with_a_virtual_function_moves() {
    let mut compilers = gccs("a class with a virtual function that moves");
    compilers.push(clang());
    for form in POLYMORPHIC {
        for compiler in &compilers {
            for standard in STANDARDS {
                let ran = run_by(form, &compiler.path, standard);
                let tag = format!("{} {} {standard}", form[0], compiler.name);
                moves(&ran, &tag, &with_unsplit(&[form[3]]), 2);
                assert!(ran.patch().contains(form[4]), "{tag}: {}", ran.patch());
                assert!(rows(&ran.summary, "unconfirmed").is_empty(), "{tag}: {}", ran.out);
            }
        }
    }
}

/// A link to the suite's clang under another word, and the directory that has it.
fn linked(word: &str) -> (case_scratch::Scratch, PathBuf) {
    let root = test_root(&format!("wp885-link-{word}"));
    let link = root.join(word);
    std::os::unix::fs::symlink(oracle::oracle().as_command_word(), &link).unwrap();
    (root, link)
}

/// Not cured. The word `clang++` has no version, so the front end parses at its default
/// level, 22, and the clang that runs is 19. For a clang of another version than the
/// level the comparison has no name of any symbol, so it refuses the type descriptor of
/// the class that moves. The whole file stays then. Before WP-885 the plan held the class
/// alone, and the rest was published here. Under the word `clang++-19` the same program
/// has the names, and the class moves.
#[test]
fn wp885_known_limit_a_compiler_that_is_not_the_one_its_word_says_holds_the_file() {
    let _back_out = one_pass::back_out_by_compiler();
    let (_versioned, versioned) = linked("clang++-19");
    let (_plain, plain) = linked("clang++");
    for form in POLYMORPHIC {
        for standard in STANDARDS {
            let tag = format!("{} {standard}", form[0]);
            let ran = run_by(form, &versioned, standard);
            moves(&ran, &tag, &with_unsplit(&[form[3]]), 2);

            let ran = run_by(form, &plain, standard);
            held_for_a_descriptor(&ran, &tag, "3app7targets");
        }
    }
}

/// Nothing is published: the comparison has no name for the type descriptor of a type
/// that has `of` in its name, and what moves in the one file stays, two entities.
fn held_for_a_descriptor(ran: &Ran, tag: &str, of: &str) {
    let end = ran.end();
    assert_eq!((end.stop, end.movers), ("base_verified", 0), "{tag}: {}", ran.out);
    assert_eq!(ran.patch(), "", "{tag}");
    let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{tag}: {}", ran.out) };
    let reason = get_str(reader, "reason").unwrap();
    let unnamed = "the front end has no name for the symbol, and a type descriptor shows \
                   nothing but its own name";
    assert!(reason.ends_with(unnamed), "{tag}: {reason}");
    let first = get_str(reader, "first").unwrap();
    assert!(first.starts_with("_ZT") && first.contains(of), "{tag}: {first}");
    let [stay] = rows(control(&ran.summary), "stays") else { panic!("{tag}: {}", ran.out) };
    let why: Vec<_> = rows(stay, "units").iter().map(|unit| get_str(unit, "reason")).collect();
    assert_eq!(why, [Some("file"); 2], "{tag}: {stay:?}");
}

/// Not cured, and with each compiler. The front end's list has rows for the type
/// descriptor of an enumeration, of a pointer and of each other type that is no class, and
/// no name in them (`not_computed`); for a class alone Slip proposes one. So a program
/// that throws such a type, or asks for its `typeid`, stays as a whole when the type
/// moves, where the plan before WP-885 held the type alone and published the rest. The
/// same program that throws the class moves it.
#[test]
fn wp885_known_loss_the_descriptor_of_a_type_that_is_no_class_holds_the_file() {
    let _back_out = one_pass::back_out_by_compiler();
    let class = "struct Kind { int a = 0; };";
    let enumeration = "enum Kind { a, b };";
    let caught = "return 0; } return 1; }";
    let of_enum = "try { throw app::tok::a; } catch (app::tok::Kind) {";
    let of_pointer = "static app::tok::Kind k; try { throw &k; } catch (app::tok::Kind *) {";
    let of_class = "try { throw app::tok::Kind(); } catch (const app::tok::Kind &) {";
    let typeid = "return typeid(app::tok::Kind) == typeid(int); }";
    let mut compilers = gccs("the type descriptor of a type that is no class");
    compilers.push(clang());
    for (tag, kind, body, moved) in [
        ("enumeration", enumeration, format!("{of_enum} {caught}"), false),
        ("pointer", class, format!("{of_pointer} {caught}"), false),
        ("typeid", enumeration, typeid.into(), false),
        ("class", class, format!("{of_class} {caught}"), true),
    ] {
        let text = format!(
            "#include <typeinfo>
namespace app {{ namespace tok {{ {kind} }} }}
namespace app {{ struct Table {{
  int size() const {{ return SIZE_OF(tok::Kind) == sizeof(tok::Kind) ? 0 : 1; }}
}}; }}
inline int described() {{ {body}
"
        );
        let value = "app::Table().size() + described() + app::other()";
        let form = [tag, &text, value, "app::Table", ""];
        for compiler in &compilers {
            for standard in STANDARDS {
                let ran = run_by(form, &compiler.path, standard);
                let tag = format!("{tag} {} {standard}", compiler.name);
                if moved {
                    moves(&ran, &tag, &with_unsplit(&["app::Table"]), 2);
                } else {
                    held_for_a_descriptor(&ran, &tag, "3app3tok4Kind");
                }
            }
        }
    }
}
