//! A run remembers each edit that was refused at its own place, by place and
//! text. The refusal does not say that the edit is wrong: another edit may have
//! broken the reader. So a later plan has the edit again, but behind the other
//! spellings of its place, and behind the original text. The remembered edits
//! of one file are tried together, when there is nothing else left to try.
//!
//! In these programs the edits in a file of macro calls break an enumeration.
//! The first plan ends with that, and a function has to stay.
use super::original_text::{
    DEF as PAIRS, DEP, End, LOOK_STAYS, OTHER, TWO, of_two_functions, patches, refused_edits,
};
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::{report, rows};
use super::wp636_stays::same_value;
use super::*;

const DEF: &str = "#ifndef TOK\n#define TOK(X)\n#endif\nTOK(ka)\nTOK(kb)\nTOK(kc)\n#undef TOK\n";
const KINDS: &str = "#pragma once\n#include \"dep/dep.h\"\n\
                     namespace legacy { namespace tok {\nenum Kind : unsigned short {\n\
                     #define TOK(X) X,\n#include \"kinds.def\"\n  NUM\n};\n} }\n";
/// `look` has to stay. It also names an enumerator itself.
const LOOK: &str = "namespace legacy { namespace tok { inline int look(Kind k) { \
                    if (k == kc) return 9; switch (k) {\n#define TOK(X) case X: return 1 + X;\n\
                    #include \"kinds.def\"\n default: return 0; } } } }\n";
const STAYS: &[&str] = &["diagnostic: legacy::tok::look(legacy::tok::Kind)"];

/// The patches of a program with `all` after `look`, whose `main` returns
/// `sum` and what `look` gives for the second enumerator, which is 2.
fn beside_look(tag: &str, all: &str, sum: &str, value: i32, end: End<'_>) -> Vec<(Value, String)> {
    let all = format!("#pragma once\n#include \"kinds.h\"\n{LOOK}{all}");
    let main = format!(
        "#include \"all.h\"\nint main() {{ return ({sum} + legacy::tok::look(legacy::tok::kb)) \
         % 200; }}\n"
    );
    let files = [("dep/dep.h", DEP), ("kinds.def", DEF), ("kinds.h", KINDS), ("all.h", &*all)];
    patches(&format!("again-{tag}"), &main, &files, value, end)
}

/// The enumeration does not compile at first, and so each `pick` refuses its
/// edit. That edit is right, and no other spelling is. It costs two judgments
/// to come back to it, however many functions there are.
#[test]
fn a_right_edit_that_a_broken_reader_refused_is_published() {
    let end = ("refusal_free", 4, STAYS, &["all.h", "m.cpp"][..]);
    for (count, value) in [(1, 4), (2, 7), (8, 46), (20, 104), (45, 42)] {
        let picks: Vec<_> = (0..count).map(|n| (n, n % 8)).collect();
        let all: String = picks
            .iter()
            .map(|(n, plus)| format!("inline int pick{n}() {{ return {plus} + tok::kc; }}\n"))
            .collect();
        let sum: Vec<_> = picks.iter().map(|(n, _)| format!("legacy::pick{n}()")).collect();
        let all = format!("namespace legacy {{\n{all}}}\n");
        let runs = beside_look(&format!("picks-{count}"), &all, &sum.join(" + "), value, end);
        for (_, patch) in runs {
            assert!(patch.contains("+namespace acme {\n"), "{patch}");
            for (n, plus) in &picks {
                let moved =
                    format!("+inline int pick{n}() {{ return {plus} + ::legacy::tok::kc; }}\n");
                assert!(patch.contains(&moved), "{count} {n}: {patch}");
                assert!(patch.contains(&format!("acme::pick{n}()")), "{count} {n}: {patch}");
            }
        }
    }
}

/// The same in the members of a class.
#[test]
fn a_right_edit_that_a_broken_reader_refused_in_a_class_is_published() {
    let all = "namespace legacy { struct P { int m() { return tok::kc; } int n = tok::kb; }; }\n";
    let end = ("refusal_free", 4, STAYS, &["all.h", "m.cpp"][..]);
    for (_, patch) in beside_look("class", all, "legacy::P().m() + legacy::P().n", 5, end) {
        let moved = "+namespace acme { struct P { int m() { return ::legacy::tok::kc; } \
                     int n = ::legacy::tok::kb; }; }\n";
        assert!(patch.contains(moved) && patch.contains("acme::P().m()"), "{patch}");
    }
}

/// The first spelling of `app`'s declaration is refused, and the next one is
/// right. The plan with the stay begins with the right one.
#[test]
fn an_edit_that_the_search_stepped_past_is_not_refused_again() {
    let all = "namespace legacy { struct Base { static int type() { return 7; } }; }\n\
               namespace app { namespace acme { struct tag; } using legacy::Base; }\n";
    let end = ("refusal_free", 4, STAYS, &["all.h", "m.cpp"][..]);
    for (summary, patch) in beside_look("past", all, "app::Base::type()", 9, end) {
        assert!(patch.contains("using ::acme::Base;"), "{patch}");
        let wrong = |r: &Value| {
            get_str(r, "blame") == Some("edited")
                && r.get("evidence").and_then(|e| get_str(e, "message"))
                    == Some("no member named 'Base' in namespace 'app::acme'")
        };
        let refused = rows(report(&summary), "blame").iter();
        let refused = refused.filter(|judged| rows(judged, "refutations").iter().any(wrong));
        assert_eq!(refused.count(), 1);
    }
}

/// [`PAIRS`] with `count` tokens more.
fn long_list(count: usize) -> String {
    let more: String = (0..count).map(|n| format!("PUNCTUATOR(p{n}, \"p\")\n")).collect();
    PAIRS.replacen("PUNCTUATOR(l_square", &format!("{more}PUNCTUATOR(l_square"), 1)
}

fn with_list<'a>(dep: &'a str, def: &'a str) -> Vec<(&'a str, &'a str)> {
    let mut files = of_two_functions(dep);
    files.retain(|(path, _)| *path != "kinds.def");
    files.push(("kinds.def", def));
    files
}

/// Each name of the list has an edit that is refused. A run takes as many
/// judgments for a long list as for a short one.
#[test]
fn a_long_list_of_refused_edits_costs_no_more_than_a_short_one() {
    for count in [2, 40] {
        let def = long_list(count);
        let stays = [&*LOOK_STAYS.replace("l_square", "p0")];
        let end = ("refusal_free", 5, &stays[..], &["m.cpp", "spell.cpp", "spell.h"][..]);
        for (summary, _) in patches(&format!("long-{count}"), TWO, &with_list(DEP, &def), 91, end) {
            assert_eq!(refused_edits(&summary, "/kinds.def"), [0, 1]);
        }
    }
}

/// Here the original texts are wrong too where `spell` moves to: each names a
/// constant of the global namespace. So the search comes back to the refused
/// edits, which are all wrong. It tries them together, in one judgment, and the
/// budget of 40 is enough to publish what is beside them.
#[test]
fn a_long_list_of_wrong_edits_is_refused_at_once() {
    for count in [2, 40] {
        let def = long_list(count);
        let names = (0..count).map(|n| format!("p{n}"));
        let names =
            ["unknown", "eof", "l_square", "r_square"].map(String::from).into_iter().chain(names);
        let names: Vec<_> =
            names.enumerate().map(|(n, name)| format!("{name} = {}", 100 + n)).collect();
        let dep = format!("{DEP}constexpr int {};\n", names.join(", "));
        let main = TWO.replace("{ return ", "{ return legacy::other(3) + ");
        let main = format!("#include \"other.h\"\n{main}");
        let mut files = with_list(&dep, &def);
        files.push(("other.h", OTHER));
        let end = ("refusal_free", 7, &[][..], &["m.cpp", "other.h"][..]);
        for (_, patch) in patches(&format!("long-wrong-{count}"), &main, &files, 94, end) {
            assert!(patch.contains("+namespace acme { inline int other(int x)"), "{patch}");
        }
    }
}

/// `pick` needs its edit in the file of the list, and it was refused there
/// together with the wrong ones. Once the enumerators have their original text
/// back, the edit for `pick` is all that is left to try. So the last try of the
/// file has only the right one in it.
#[test]
fn a_right_edit_in_the_file_of_the_wrong_ones_is_published() {
    let used = "#ifdef USE\nUSE(r_square)\n#undef USE\n#endif\n";
    let pick = "#pragma once\n#include \"kinds.h\"\n\
                namespace legacy { namespace tok { inline int pick() { return 0\n\
                #define USE(X) + X\n#include \"kinds.def\"\n; } } }\n";
    let def = format!("{PAIRS}{used}");
    let mut files = with_list(DEP, &def);
    files.push(("pick.h", pick));
    let main = TWO.replace("{ return ", "{ return legacy::tok::pick() + ");
    let main = format!("#include \"pick.h\"\n{main}");
    let changed = ["kinds.def", "m.cpp", "pick.h", "spell.cpp", "spell.h"];
    let end = ("refusal_free", 6, &[LOOK_STAYS][..], &changed[..]);
    for (_, patch) in patches("same-file", &main, &files, 93, end) {
        assert!(patch.contains("+USE(::legacy::tok::r_square)\n"), "{patch}");
        assert!(!patch.contains("PUNCTUATOR(::"), "{patch}");
    }
}

/// The same text is refused in `d0.def` and right in `h0.h`, so a refusal is
/// for a place and not only for a text: `u2` moves.
#[test]
fn a_text_that_was_refused_at_one_place_is_written_at_another() {
    let main = r##"#include "h0.h"
namespace legacy {  int u6(){ int n=0; using namespace legacy::tok;
#define F(X) n=n*3+(X);
#include "d0.def"
#undef F
return n%50; } }
namespace legacy { inline int other(int x){return x;} }
int got_r(); int got_s();
int main(){ return legacy::other(::legacy::tok::u1()+::legacy::u6()+got_r()*3+got_s())%200; }
"##;
    let files = [
        (
            "dep/dep.h",
            r##"#pragma once
namespace legacy { int unrelated(); }
namespace acme { constexpr int k0a=40;constexpr int k0b=41;constexpr int k0c=42; }
"##,
        ),
        (
            "d0.def",
            r##"F(k0a)
F(k0b)
F(k0c)
"##,
        ),
        (
            "h0.h",
            r##"#pragma once
#include "dep/dep.h"
#define ID(X) X
#define LEN(X) ((void)sizeof(X),(int)sizeof(#X))
#define CALL(X,A) X(A)
namespace legacy::tok {
#define F(X) inline constexpr int X=__COUNTER__%7+1;
#include "d0.def"
#undef F
}
namespace legacy { struct M0 {
#define F(X) int X=0;
#include "d0.def"
#undef F
}; }
namespace legacy::tok {  inline int u1(){ int n=0;
#define F(X) n+=(int)sizeof(#X)*0+X;
#include "d0.def"
#undef F
return n%50; } }
namespace legacy { inline int u2(char (&)[ID(tok::k0c)+3]){ return 2; } inline int u2(...){return 22;} }
"##,
        ),
        (
            "h1.h",
            r##"#pragma once
#include "h0.h"
namespace legacy { inline int u3(char (&)[ID(tok::k0c)+3]){ return 3; } }
namespace legacy::in { using namespace ::legacy::tok; inline int u4(){ int n=0;
#define F(X) n=n*3+(X);
#include "d0.def"
#undef F
return n%50; } }
"##,
        ),
        (
            "r.cpp",
            r##"#include "h0.h"
#include "h1.h"
namespace legacy { int u5(char (&)[tok::k0a+3]){ return 5; } }
int got_r(){ return ::legacy::tok::u1()+::legacy::in::u4(); }
"##,
        ),
        (
            "s.cpp",
            r##"#include "h0.h"
#include "h1.h"
namespace legacy { constexpr int u7=LEN(tok::k0b)%16; }
int got_s(){ return ::legacy::u7+::legacy::tok::u1()+::legacy::in::u4(); }
"##,
        ),
    ];
    let policy =
        "stay legacy::tok::k0a\nstay legacy::tok::k0b\nstay legacy::tok::k0c\nstay legacy::u3\n";
    for standard in ["c++17", "c++20", "c++23"] {
        let root = test_root(&format!("again-same-text-{standard}"));
        let options = &["--judged-control"];
        let summary = run_with_standard(&root, "40", main, policy, &files, options, standard);
        same_value(standard, &root, &summary, 129);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains("+namespace acme { inline int u2("), "{standard}: {patch}");
    }
}
