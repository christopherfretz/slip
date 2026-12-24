//! A file of macro calls that is included more than once. The argument of its
//! macro declares an enumerator in one inclusion and names it in another one.
//! If the enumeration stays and a function with the other inclusion moves, then
//! the name has to be qualified in the one and must not be in the other: `enum
//! Kind { ::legacy::tok::l_square }` is no declaration. No spelling suits both,
//! and the original text suits both if the function finds the name otherwise.
//!
//! So the judged engine tries the original texts of the refused places as the
//! last thing of a search: all in one image, once in a run. An edit that was
//! refused at its own place is not written again for a later plan of the run.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::{report, rows};
use super::wp636_stays::{answered, causes, same_value};
use super::*;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

/// The enumeration is declared in what nobody may change, so it stays.
const DEP: &str = "#pragma once\nnamespace legacy { int unrelated(); \
                   namespace tok { enum Kind : unsigned short; } }\n";
const DEF: &str = "#ifndef TOK\n#define TOK(X)\n#endif\n\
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
const OTHER: &str = "#pragma once\nnamespace legacy { inline int other(int x) { return x; } }\n";
const NAMES: &str = "constexpr int unknown = 10, eof = 9, l_square = 7, r_square = 8;";

/// How a run ends: the stop, all judgments, what stayed and why, and the files
/// that are changed.
type End<'a> = (&'a str, u64, &'a [&'a str], &'a [&'a str]);

/// The program returns `value` before and after, with each compiler.
fn ends(tag: &str, main: &str, files: &[(&str, &str)], value: i32, end: End<'_>) -> Vec<Value> {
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
        summary
    });
    summaries.into()
}

/// The judgments that refused an edit in `file`, in order.
fn refused_edits(summary: &Value, file: &str) -> Vec<u64> {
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

const TWO: &str = "#include \"spell.h\"\n#include \"look.h\"\nint main() \
                   { return legacy::spell(legacy::tok::l_square) - legacy::tok::look(legacy::tok::eof) \
                   + 'e'; }\n";

fn of_two_functions(dep: &str) -> Vec<(&str, &str)> {
    let one = of_one_function(dep, DEF).into_iter();
    one.chain([("look.h", LOOK_H), ("look.cpp", LOOK)]).collect()
}

const LOOK_STAYS: &str = "diagnostic: use of undeclared identifier 'l_square': all of look.cpp: \
                          legacy::tok::look(legacy::tok::Kind); legacy::tok::names";

/// One function finds the original text and moves. The other one does not, so it
/// stays, and the plan for that does not have the refused edit again.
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
    let end = ("refusal_free", 4, &[LOOK_STAYS][..], &["m.cpp", "more.cpp", "other.h"][..]);
    ends("next", &main, &files, 94, end);
}

/// STATED LIMIT: the refused enumerators break the declaration of `pick`, and
/// that refuses the edit of its call, which has no other spelling. The original
/// text of the call cannot be right while `pick` moves, so the last image is
/// refused, and everything stays. To move `pick` and `spell` would be right.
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
    ends("cascade", &main, &files, 91, ("base_verified", 7, &stays, &[]));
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
    let stays = ["finding: legacy::one()", LOOK_STAYS];
    ends("opening", main, &files, 106, ("refusal_free", 5, &stays, &["m.cpp", "other.h"]));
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
