//! A file of macro calls that is included more than once. The argument of its
//! macro declares an enumerator in one inclusion and names it in another one.
//! If the enumeration stays and a function with the other inclusion moves, then
//! the name has to be qualified in the one and must not be in the other: `enum
//! Kind { ::legacy::tok::l_square }` is no declaration. No spelling suits both,
//! and the original text suits both if the function finds the name otherwise.
//!
//! So the judged engine tries the original texts of the refused places as the
//! last thing of a search: all in one image, once in a run. In a later plan an
//! edit that was refused at its own place comes after the others of that place:
//! see `refused_again`.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::{report, rows};
use super::wp636_stays::{answered, causes, same_value};
use super::*;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

/// The enumeration is declared in what nobody may change, so it stays.
pub(super) const DEP: &str = "#pragma once\nnamespace legacy { int unrelated(); \
                   namespace tok { enum Kind : unsigned short; } }\n";
pub(super) const DEF: &str = "#ifndef TOK\n#define TOK(X)\n#endif\n\
                   #ifndef PUNCTUATOR\n#define PUNCTUATOR(X, Y) TOK(X)\n#endif\n\
                   TOK(unknown)\nTOK(eof)\n\
                   PUNCTUATOR(l_square, \"[\")\nPUNCTUATOR(r_square, \"]\")\n\
                   #undef PUNCTUATOR\n#undef TOK\n";
const KINDS: &str = "#pragma once\n#include \"dep/dep.h\"\n\
                     namespace legacy { namespace tok {\nenum Kind : unsigned short {\n\
                     #define TOK(X) X,\n#include \"kinds.def\"\n  NUM\n};\n} }\n";
/// `spell` finds the enumerators through its directive wherever it is.
const SPELL_H: &str = "#pragma once\n#include \"kinds.h\"\n\
                       namespace legacy { int spell(tok::Kind k); }\n";
const SPELL: &str = "#include \"spell.h\"\nnamespace legacy {\nusing namespace tok;\n\
                     int spell(tok::Kind k) {\n  switch (k) {\n\
                     #define PUNCTUATOR(X, Y) case X: return Y[0];\n#include \"kinds.def\"\n  \
                     default: return 0;\n  }\n}\n}\n";
/// `look` finds them because it is in their namespace, so it has to stay.
const LOOK_H: &str = "#pragma once\n#include \"kinds.h\"\n\
                      namespace legacy { namespace tok { int look(Kind k); } }\n";
const LOOK: &str = "#include \"look.h\"\nnamespace legacy { namespace tok {\n\
                    static const char *const names[] = {\n#define TOK(X) #X,\n\
                    #include \"kinds.def\"\n  nullptr };\n\
                    int look(Kind k) {\n  switch (k) {\n\
                    #define PUNCTUATOR(X, Y) case X: return Y[0];\n#include \"kinds.def\"\n  \
                    default: return names[k][0];\n  }\n}\n} }\n";
pub(super) const OTHER: &str =
    "#pragma once\nnamespace legacy { inline int other(int x) { return x; } }\n";
const NAMES: &str = "constexpr int unknown = 10, eof = 9, l_square = 7, r_square = 8;";

/// How a run ends: the stop, all judgments, what stayed and why, and the files
/// that are changed.
pub(super) type End<'a> = (&'a str, u64, &'a [&'a str], &'a [&'a str]);

fn ends(tag: &str, main: &str, files: &[(&str, &str)], value: i32, end: End<'_>) -> Vec<Value> {
    let runs = patches(tag, main, files, value, end);
    runs.into_iter().map(|(summary, _)| summary).collect()
}

/// The program returns `value` before and after, with each compiler. The patch
/// is empty if nothing is published.
pub(super) fn patches(
    tag: &str,
    main: &str,
    files: &[(&str, &str)],
    value: i32,
    end: End<'_>,
) -> Vec<(Value, String)> {
    let summaries = STANDARDS.map(|standard| {
        let root = test_root(&format!("original-text-{tag}-{standard}"));
        let summary =
            run_with_standard(&root, "40", main, "", files, &["--judged-control"], standard);
        let stop = get_str(&summary, "stop_reason").unwrap();
        let judgments = get_u64(&summary, "judge_rounds").unwrap();
        let changed: Vec<_> = rows(&summary, "changed_files")
            .iter()
            .map(|file| {
                let path = file.as_str().or_else(|| get_str(file, "path")).unwrap();
                path.rsplit_once('/').map_or(path, |(_, name)| name)
            })
            .collect();
        let stays = causes(&root, &summary);
        let stays: Vec<_> = stays.iter().map(String::as_str).collect();
        assert_eq!((stop, judgments, &stays[..], &changed[..]), end, "{tag} {standard}");
        same_value(standard, &root, &summary, value);
        (summary, fs::read_to_string(root.join("final.patch")).unwrap_or_default())
    });
    summaries.into()
}

/// The judgments that refused an edit in `file`, in order.
pub(super) fn refused_edits(summary: &Value, file: &str) -> Vec<u64> {
    let mut rounds: Vec<_> = rows(report(summary), "blame")
        .iter()
        .filter(|judged| {
            rows(judged, "refutations").iter().any(|r| {
                let path = r.get("target").and_then(|at| get_str(at, "path"));
                get_str(r, "blame") == Some("edited") && path.is_some_and(|p| p.ends_with(file))
            })
        })
        .map(|judged| get_u64(judged, "verify_round").unwrap() - (1 << 63))
        .collect();
    rounds.sort_unstable();
    rounds
}

fn of_one_function<'a>(dep: &'a str, def: &'a str) -> [(&'a str, &'a str); 5] {
    [
        ("dep/dep.h", dep),
        ("kinds.def", def),
        ("kinds.h", KINDS),
        ("spell.h", SPELL_H),
        ("spell.cpp", SPELL),
    ]
}

const ONE: &str = "#include \"spell.h\"\nint main() \
                   { return legacy::spell(legacy::tok::l_square) - legacy::spell(legacy::tok::eof); }\n";

/// The original text is right in both inclusions. It is the last thing that is
/// tried, and nothing has to stay.
#[test]
fn the_original_text_is_right_in_both_inclusions() {
    let end = ("refusal_free", 3, &[][..], &["m.cpp", "spell.cpp", "spell.h"][..]);
    for summary in ends("one", ONE, &of_one_function(DEP, DEF), 91, end) {
        assert_eq!(refused_edits(&summary, "/kinds.def"), [0, 1]);
    }
}

pub(super) const TWO: &str = "#include \"spell.h\"\n#include \"look.h\"\nint main() \
                   { return legacy::spell(legacy::tok::l_square) - legacy::tok::look(legacy::tok::eof) \
                   + 'e'; }\n";

pub(super) fn of_two_functions(dep: &str) -> Vec<(&str, &str)> {
    let one = of_one_function(dep, DEF).into_iter();
    one.chain([("look.h", LOOK_H), ("look.cpp", LOOK)]).collect()
}

pub(super) const LOOK_STAYS: &str = "diagnostic: use of undeclared identifier 'l_square': all of look.cpp: \
                          legacy::tok::look(legacy::tok::Kind); legacy::tok::names";

/// One function finds the original text and moves. The other one does not, so it
/// stays, and the plan for that does not need the refused edit again.
#[test]
fn of_two_functions_the_one_that_finds_the_original_text_moves() {
    let end = ("refusal_free", 5, &[LOOK_STAYS][..], &["m.cpp", "spell.cpp", "spell.h"][..]);
    for summary in ends("two", TWO, &of_two_functions(DEP), 91, end) {
        assert_eq!(refused_edits(&summary, "/kinds.def"), [0, 1]);
    }
}

fn beside_another(dep: &str) -> [(&str, &str); 6] {
    [
        ("dep/dep.h", dep),
        ("kinds.def", DEF),
        ("kinds.h", KINDS),
        ("look.h", LOOK_H),
        ("look.cpp", LOOK),
        ("other.h", OTHER),
    ]
}

const BESIDE: &str = "#include \"look.h\"\n#include \"other.h\"\nint main() \
                      { return legacy::tok::look(legacy::tok::l_square) + legacy::other(3); }\n";

/// The form of a real compiler's tokens: the function and the names stay, and
/// what has nothing to do with them moves.
#[test]
fn a_function_that_needs_the_edit_stays_and_the_rest_moves() {
    let end = ("refusal_free", 3, &[LOOK_STAYS][..], &["m.cpp", "other.h"][..]);
    for summary in ends("beside", BESIDE, &beside_another(DEP), 94, end) {
        assert_eq!(refused_edits(&summary, "/kinds.def"), [0]);
    }
}

/// The original text compiles where the function moves to, and names something
/// else there. It is refused, and the function stays.
#[test]
fn an_original_text_that_names_another_entity_is_never_published() {
    for (place, names) in [
        ("destination", format!("namespace acme {{ {NAMES} }}")),
        ("global", NAMES.to_owned()),
        // The directive of `spell` finds these, and so would `look`.
        ("inner", format!("namespace acme {{ namespace tok {{ {NAMES} }} }}")),
    ] {
        let dep = &format!("{DEP}{names}\n");
        for standard in STANDARDS {
            for (tag, main, files, value) in [
                ("one", ONE, of_one_function(dep, DEF).to_vec(), 91),
                ("two", TWO, of_two_functions(dep), 91),
                ("beside", BESIDE, beside_another(dep).to_vec(), 94),
            ] {
                let tag = format!("{place}-{tag}-{standard}");
                let root = test_root(&format!("original-text-wrong-{tag}"));
                let options = &["--judged-control"];
                let summary = run_with_standard(&root, "40", main, "", &files, options, standard);
                same_value(standard, &root, &summary, value);
                let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                let moves = |file: &str| patch.contains(&format!("+++ {file}"));
                assert!(
                    !["kinds.def", "look.cpp", "spell.cpp"].into_iter().any(moves),
                    "{tag}: {patch}"
                );
                assert_eq!(moves("other.h"), main == BESIDE, "{tag}: {patch}");
            }
        }
    }
}

/// The first spelling of `app`'s declaration is wrong, and the edit in `main`
/// fails only for that reason. It has no other spelling, so nothing may put the
/// original text there while `app` still has a step left.
#[test]
fn a_right_edit_that_fails_for_another_one_is_kept() {
    let two = "#pragma once\n#include \"dep/dep.h\"\n#define ID(X) X\n\
               namespace legacy { struct Base { static int type() { return 7; } }; }\n\
               namespace app { namespace acme { struct tag; } using legacy::Base; }\n\
               namespace legacy { namespace two { using app::Base; } }\n";
    let main = "#include \"two.h\"\nint main() { return ID(::legacy::two::Base)::type(); }\n";
    let files = [("dep/dep.h", DEP), ("two.h", two)];
    ends("follows", main, &files, 7, ("refusal_free", 2, &[], &["m.cpp", "two.h"]));
}

/// The same behind an enumeration that the refused edits break. The next plan
/// has the right edit again.
#[test]
fn a_right_edit_that_fails_for_a_refused_one_is_in_the_next_plan() {
    let other = "#pragma once\n#include \"kinds.h\"\n#define ID(X) X\n\
                 namespace app { using legacy::tok::r_square; }\n\
                 namespace legacy { namespace two { using app::r_square; } \
                 inline int other(int x) { return x; } }\n";
    let more = "#include \"other.h\"\nint more() { return ID(::legacy::two::r_square); }\n";
    let main = BESIDE.replace("int main", "int more();\nint main").replace("(3)", "(more())");
    let mut files = beside_another(DEP).to_vec();
    files.retain(|(path, _)| *path != "other.h");
    files.extend([("other.h", other), ("more.cpp", more)]);
    let end = ("refusal_free", 5, &[LOOK_STAYS][..], &["m.cpp", "more.cpp", "other.h"][..]);
    ends("next", &main, &files, 94, end);
}

/// STATED LIMIT: the refused enumerators break the declaration of `pick`, and
/// that refuses the edit of its call, which has no other spelling. The original
/// text cannot be right while `pick` moves. So the first search ends with `pick`
/// as a cause, and it stays before a later plan could come back to its edit. In
/// the end everything stays. To move `pick` and `spell` would be right.
#[test]
fn limit_a_right_edit_that_was_refused_for_another_one_is_given_up() {
    let spell = SPELL_H.replace(
        "int spell(tok::Kind k);",
        "int spell(tok::Kind k); inline int pick(char (&)[tok::r_square + 3]) { return 0; }",
    );
    let main = TWO.replace("{ return ", "{ char a[6]; return legacy::pick(a) + ");
    let mut files = of_two_functions(DEP);
    files.retain(|(path, _)| *path != "spell.h");
    files.push(("spell.h", &spell));
    let stays = [
        "diagnostic: legacy::pick(char (&)[6])",
        "diagnostic: legacy::spell(legacy::tok::Kind)",
        LOOK_STAYS,
    ];
    ends("cascade", &main, &files, 91, ("base_verified", 9, &stays, &[]));
}

/// The refused image also has an opening that nothing is wrong with, beside one
/// of a function that another file defines for the new namespace. The next plan
/// has it again, as the names that go with it: that function stays, and `other`
/// moves.
#[test]
fn an_opening_that_was_refused_beside_a_refused_edit_is_in_the_next_plan() {
    let main = "#include \"other.h\"\nnamespace legacy { inline int one() { return 7; } }\n\
                int looked();\nint beside();\nint main() { \
                return looked() + legacy::other(3) + legacy::one() + beside(); }\n";
    let look =
        format!("{LOOK}int looked() {{ return legacy::tok::look(legacy::tok::l_square); }}\n");
    let mut files = beside_another(DEP).to_vec();
    files.retain(|(path, _)| *path != "look.cpp");
    files.extend([
        ("look.cpp", &*look),
        (
            "beside.cpp",
            "namespace acme { inline int one() { return 5; } }\n\
             int beside() { return acme::one(); }\n",
        ),
    ]);
    // The last image has the edits of the list again.
    let look = LOOK_STAYS.replace("use of undeclared identifier 'l_square'", "expected identifier");
    let stays = ["finding: legacy::one()", &*look];
    ends("opening", main, &files, 106, ("refusal_free", 6, &stays, &["m.cpp", "other.h"]));
}

/// The type of `make` is in a declaration that stays, so `make` stays, and the
/// report says why. That the original text of its namespace would also do is no
/// reason to keep back what is beside it.
#[test]
fn a_declaration_that_stays_does_so_with_its_cause() {
    let main = "#define UE(x) using FE::x;\n\
                namespace legacy { inline auto make = [] { enum E { a = 7 }; return a; };\n\
                using FE = decltype(make());\nint unrelated() { return 0; } }\n\
                namespace legacy { UE(a) }\n\
                namespace legacy { inline int g() { return static_cast<int>(a); } }\n\
                int main() { return legacy::g() + legacy::unrelated(); }\n";
    let policy = "stay legacy::FE\nstay legacy::a\nstay legacy::g\n";
    // C++17 has no using-declaration for an enumerator of an enumeration.
    for standard in &STANDARDS[1..] {
        let root = test_root(&format!("original-text-cause-{standard}"));
        let summary =
            run_with_standard(&root, "40", main, policy, &[], &["--judged-control"], standard);
        answered(&root, &summary, &["m.cpp: split"], "refusal_free", &["split: legacy::make"]);
        assert_eq!(get_u64(&summary, "judge_rounds"), Some(3), "{standard}");
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains("namespace acme {\n int unrelated()"), "{standard}: {patch}");
        same_value(standard, &root, &summary, 7);
    }
}

/// The concept `{name}` stays, as it is declared by one macro together with a
/// function that stays. Whether `call` is found for a type decides its value.
fn concept(n: usize, name: &str, call: &str) -> String {
    format!(
        "#pragma once\n\
         #define BOTH_{name}{n} template <class T> concept {name}{n} = \
         requires(const T &t) {{ {call}{n}(t, 0); }}; void keep{name}{n}();\n\
         namespace legacy {{\nBOTH_{name}{n}\n}}\n"
    )
}

/// The files, the policy and `main` of a chain of `length`. Link `n` asks
/// whether `probe{n}` is found for the type `X{n-1}` of the link before. That
/// changes when the one stays and the other moves, so each link breaks for the
/// stay of the link before it, and then its own type stays. With `second` it
/// asks for `look{n}` too, in a source of its own.
fn chain(length: usize, second: bool) -> (Vec<(String, String)>, String, String) {
    let mut files =
        vec![("x0.h".into(), "#pragma once\nnamespace acme { struct X0 {}; }\n".into())];
    let (mut policy, mut main, mut sum) = (String::new(), String::new(), String::new());
    for n in 1..=length {
        let last = n - 1;
        let x = if n == 1 { "acme::X0".into() } else { format!("X{last}") };
        let includes = |name: &str| format!("#include \"x{last}.h\"\n#include \"{name}{n}.h\"\n");
        files.extend([
            (
                format!("x{n}.h"),
                format!("#pragma once\nnamespace legacy {{ struct X{n} {{}}; }}\n"),
            ),
            (format!("c{n}.h"), concept(n, "C", "probe")),
            (
                format!("v{n}.cpp"),
                format!(
                    "{}namespace legacy {{\nstruct X{n};\nint probe{n}(const {x} &, int);\n\
                     template <class T> constexpr int v{n} = C{n}<T> ? 50 : 7;\n\
                     int g{n}() {{ return v{n}<{x}>; }}\n}}\n\
                     void legacy::keepC{n}() {{}}\nint got{n}() {{ return legacy::g{n}(); }}\n",
                    includes("c")
                ),
            ),
        ]);
        writeln!(policy, "stay legacy::keepC{n}").unwrap();
        writeln!(main, "int got{n}();").unwrap();
        write!(sum, " + got{n}()").unwrap();
        if !second {
            continue;
        }
        files.extend([
            (format!("d{n}.h"), concept(n, "D", "look")),
            (
                format!("w{n}.cpp"),
                format!(
                    "{}namespace legacy {{\nint look{n}(const {x} &, int);\n\
                     template <class T> int f{n}(T) {{ return 7; }}\n\
                     template <D{n} T> int f{n}(T) {{ return 50; }}\n\
                     int e{n}() {{ return f{n}({x}{{}}); }}\n}}\n\
                     void legacy::keepD{n}() {{}}\nint saw{n}() {{ return legacy::e{n}(); }}\n",
                    includes("d")
                ),
            ),
        ]);
        writeln!(policy, "stay legacy::keepD{n}").unwrap();
        writeln!(main, "int saw{n}();").unwrap();
        write!(sum, " + saw{n}()").unwrap();
    }
    main = format!(
        "#include \"other.h\"\n{main}int main() {{ return (legacy::other(3){sum}) % 100; }}\n"
    );
    files.push(("other.h".into(), OTHER.into()));
    (files, policy, main)
}

/// How a run of [`chain`] with `budget` judgments ends, and how many it took.
fn run_chain(length: usize, second: bool, budget: u64, standard: &str) -> (String, u64) {
    let summary = summary_of_chain(length, second, budget, standard);
    let stop = get_str(&summary, "stop_reason").unwrap();
    (stop.into(), get_u64(&summary, "judge_rounds").unwrap())
}

/// `other` moves in what is published, whatever stays. The text says that the
/// trial took a judgment if the budget was too small after it.
fn summary_of_chain(length: usize, second: bool, budget: u64, standard: &str) -> Value {
    let (files, policy, main) = chain(length, second);
    let files: Vec<_> = files.iter().map(|(path, text)| (&**path, &**text)).collect();
    let tag = format!("original-text-chain-{length}-{second}-{budget}-{standard}");
    let root = test_root(&tag);
    let (rounds, engine) = (budget.to_string(), ["--judged-control"]);
    let summary = run_with_standard(&root, &rounds, &main, &policy, &files, &engine, standard);
    // The first link has 7 for each source, and each other link 50.
    let sources = if second { 2 } else { 1 };
    let value = (3 + sources * (7 + 50 * (length - 1))) % 100;
    same_value(standard, &root, &summary, value.try_into().unwrap());
    let stop = get_str(&summary, "stop_reason").unwrap();
    let read = |name| fs::read_to_string(root.join(name)).unwrap_or_default();
    let moved = read("final.patch").contains("namespace acme { inline int other");
    assert_eq!(moved, stop == "refusal_free", "{tag}");
    let took = "1 judgment(s) of the budget went to trials of original texts: \
                a larger --judge-rounds may publish\n";
    let spent = stop == "budget_exhausted" && budget > 1;
    assert_eq!(read("stdout").contains(took), spent, "{tag}");
    summary
}

/// What the trial costs, in one program. The first search takes one judgment
/// for its answer and one for the trial. With just these two the trial is not
/// made, and the second one is for the plan with the stay. With one the run
/// ends with the first answer. The summary has the trial in its own search.
#[test]
fn the_trial_is_a_judgment_of_the_first_search_if_one_more_is_left() {
    for standard in &STANDARDS[1..] {
        // Of each search: its judgments, and how many the trial took of them.
        let last = [1, 0];
        let ends: [(_, _, &[_]); 4] = [
            (40, "refusal_free", &[[2, 1], [1, 0], last]),
            (3, "refusal_free", &[[2, 1], last]),
            (2, "refusal_free", &[[1, 0], last]),
            (1, "budget_exhausted", &[last]),
        ];
        for (budget, stop, searches) in ends {
            let summary = summary_of_chain(1, false, budget, standard);
            let control = report(&summary).get("judged_control").unwrap();
            let judged = |search: &Value| {
                ["judgments", "original_text_judgments"].map(|name| get_u64(search, name).unwrap())
            };
            let judged: Vec<_> =
                rows(control, "stays").iter().chain([control]).map(judged).collect();
            assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{standard} {budget}");
            assert_eq!(judged, searches, "{standard} {budget}");
            let all = searches.iter().map(|search: &[u64; 2]| search[0]).sum();
            assert_eq!(get_u64(&summary, "judge_rounds"), Some(all), "{standard} {budget}");
        }
    }
}

/// Each link costs two judgments, since it breaks only when the one before it
/// stays. The trial of the original texts, the search that it takes to keep back a
/// concept after its user and the second try of a refused edit are paid once,
/// however long the chain is.
#[test]
fn a_chain_of_stays_costs_the_same_for_each_link() {
    let end = |judgments| ("refusal_free".to_string(), judgments);
    for standard in &STANDARDS[1..] {
        for (second, judged) in [(false, [4, 6, 8, 10]), (true, [7, 9, 11, 13])] {
            let run = |length| run_chain(length, second, 40, standard);
            assert_eq!([1, 2, 3, 4].map(run), judged.map(end), "{standard} {second}");
        }
    }
}

/// The last judgment of a budget is for the plan after a stay and not for the
/// original texts, so two judgments are enough to publish what is beside.
#[test]
fn the_original_texts_never_take_the_last_judgment() {
    for standard in &STANDARDS[1..] {
        for second in [false, true] {
            let end = run_chain(4, second, 2, standard);
            assert_eq!(end, ("refusal_free".into(), 2), "{standard} {second}");
        }
    }
}

/// A KNOWN LIMIT, not wanted behaviour. The budget is enough for the stays of
/// the chain, but not for the trial of the original texts, the one search more
/// that a refused edit can cost and its second try. The run then publishes nothing and says
/// what the trial took. With a few judgments more it publishes.
#[test]
fn limit_a_tight_budget_ends_a_chain_after_the_trial_of_the_original_texts() {
    let ends = [
        (false, 8, "budget_exhausted", 8),
        (false, 9, "refusal_free", 9),
        (true, 10, "budget_exhausted", 10),
        (true, 11, "budget_exhausted", 11),
        (true, 12, "refusal_free", 12),
    ];
    for standard in &STANDARDS[1..] {
        for (second, budget, stop, judgments) in ends {
            let end = run_chain(4, second, budget, standard);
            assert_eq!(end, (stop.into(), judgments), "{standard} {second} {budget}");
        }
    }
}

/// The same limit at the default budget of 40. Without the trial, 40 judgments
/// are just enough for this chain.
#[test]
#[ignore = "20 links with 40 judgments: 73 s of CPU time for one run at one standard"]
fn limit_the_default_budget_ends_a_chain_of_twenty() {
    assert_eq!(run_chain(20, false, 40, "c++23"), ("budget_exhausted".into(), 40));
}

/// As above, with a second reader for each link.
#[test]
#[ignore = "19 links with 40 judgments: 142 s of CPU time for one run at one standard"]
fn limit_the_default_budget_ends_a_chain_of_nineteen_with_a_second_reader() {
    assert_eq!(run_chain(19, true, 40, "c++23"), ("budget_exhausted".into(), 40));
}
