//! A run remembers each edit that was refused at its own place, by place and
//! text. The refusal does not say that the edit is wrong: another edit may have
//! broken the reader. So a later plan has the edit again, but behind the other
//! spellings of its place, and behind the original text. The remembered edits
//! of one file are tried together, when there is nothing else left to try. The
//! files whose edits can all have been refused for another one go first.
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
        let all: Vec<_> = picks
            .iter()
            .map(|(n, plus)| format!("inline int pick{n}() {{ return {plus} + tok::kc; }}\n"))
            .collect();
        let sum: Vec<_> = picks.iter().map(|(n, _)| format!("legacy::pick{n}()")).collect();
        let all = format!("namespace legacy {{\n{}}}\n", all.concat());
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

/// `app`'s declaration has two spellings. The first one names `app::acme`.
const BASE: &str = "namespace legacy { struct Base { static int type() { return 7; } }; }\n\
                    namespace app { namespace acme { struct tag; } using legacy::Base; }\n";

/// How many judgments refused that first spelling.
fn refused_in_app(summary: &Value) -> usize {
    let wrong = |r: &Value| {
        get_str(r, "blame") == Some("edited")
            && r.get("evidence").and_then(|e| get_str(e, "message"))
                == Some("no member named 'Base' in namespace 'app::acme'")
    };
    let judged = rows(report(summary), "blame").iter();
    judged.filter(|judged| rows(judged, "refutations").iter().any(wrong)).count()
}

/// The first spelling of `app`'s declaration is refused, and the next one is
/// right. The plan with the stay begins with the right one.
#[test]
fn an_edit_that_the_search_stepped_past_is_not_refused_again() {
    let end = ("refusal_free", 4, STAYS, &["all.h"][..]);
    for (summary, patch) in beside_look("past", BASE, "app::Base::type()", 9, end) {
        assert!(patch.contains("using ::acme::Base;"), "{patch}");
        assert_eq!(refused_in_app(&summary), 1);
    }
}

/// [`PAIRS`] with `count` tokens more.
fn long_list(count: usize) -> String {
    let more: Vec<_> = (0..count).map(|n| format!("PUNCTUATOR(p{n}, \"p\")\n")).collect();
    PAIRS.replacen("PUNCTUATOR(l_square", &format!("{}PUNCTUATOR(l_square", more.concat()), 1)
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
        for (summary, _) in
            patches(&format!("again-long-{count}"), TWO, &with_list(DEP, &def), 91, end)
        {
            assert_eq!(refused_edits(&summary, "/kinds.def"), [0, 1]);
        }
    }
}

/// Here the original texts are wrong too where `spell` moves to: each names a
/// constant of the global namespace. So the search comes back to the refused
/// edits, which are all wrong. It tries them together, in one judgment, and the
/// budget of 40 is enough to publish what is beside them. That is `other` and
/// `Base`, and the spelling that the search stepped past is not refused again.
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
        let main = TWO.replace("{ return ", "{ return app::Base::type() + legacy::other(3) + ");
        let main = format!("#include \"base.h\"\n#include \"other.h\"\n{main}");
        let mut files = with_list(&dep, &def);
        let base = format!("#pragma once\n{BASE}");
        files.extend([("other.h", OTHER), ("base.h", &base)]);
        let stays = [
            "finding: legacy::tok::look(legacy::tok::Kind)",
            "diagnostic: reference to 'p0' is ambiguous: all of spell.cpp: \
             legacy::spell(legacy::tok::Kind)",
        ];
        let end = ("refusal_free", 7, &stays[..], &["base.h", "m.cpp", "other.h"][..]);
        let tag = format!("again-long-wrong-{count}");
        for (summary, patch) in patches(&tag, &main, &files, 101, end) {
            assert!(patch.contains("+namespace acme { inline int other(int x)"), "{patch}");
            assert!(patch.contains("using ::acme::Base;"), "{patch}");
            assert_eq!(refused_in_app(&summary), 1);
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
    for (_, patch) in patches("again-same-file", &main, &files, 94, end) {
        assert!(patch.contains("+USE(::legacy::tok::r_square)\n"), "{patch}");
        assert!(!patch.contains("PUNCTUATOR(::"), "{patch}");
    }
}

/// Here a second function has to stay, in a source of its own. In the plan for
/// that, both the right edits of `all.h` and the wrong ones of the list are
/// left to try. Together they would all be refused once more. But only the list
/// had the first error of a reader, so `all.h` is tried alone, and before it.
#[test]
fn right_edits_are_tried_before_the_file_that_broke_their_reader() {
    let picks: Vec<_> =
        (0..3).map(|n| format!("inline int pick{n}() {{ return {n} + tok::kc; }}\n")).collect();
    let all = format!(
        "#pragma once\n#include \"kinds.h\"\n{LOOK}namespace legacy {{\n{}}}\n",
        picks.concat()
    );
    let two = LOOK.replace("inline int look", "int look2");
    let two = format!(
        "#include \"all.h\"\n{two}int two() {{ return legacy::tok::look2(legacy::tok::ka); }}\n"
    );
    let main = "#include \"all.h\"\nint two();\nint main() { return legacy::pick0() \
                + legacy::pick1() + legacy::pick2() + two() + legacy::tok::look(legacy::tok::kb); }\n";
    let files = [
        ("dep/dep.h", DEP),
        ("kinds.def", DEF),
        ("kinds.h", KINDS),
        ("all.h", &*all),
        ("two.cpp", &*two),
    ];
    let second = "diagnostic: use of undeclared identifier 'ka': all of two.cpp: \
                  legacy::tok::look2(legacy::tok::Kind)";
    let stays = [STAYS[0], second];
    let end = ("refusal_free", 7, &stays[..], &["all.h", "m.cpp"][..]);
    for (_, patch) in patches("again-files", main, &files, 12, end) {
        for n in 0..3 {
            let moved = format!("+inline int pick{n}() {{ return {n} + ::legacy::tok::kc; }}\n");
            assert!(patch.contains(&moved), "{patch}");
        }
    }
}

/// A KNOWN LIMIT, not wanted behaviour. The list also has the name for `pick`,
/// and only its edit is right there. It is tried in one image with the wrong
/// ones of the same file, so all fall together and everything stays. To move
/// `pick` would be right, and would take 14 judgments if each of these few
/// edits were tried apart.
#[test]
fn limit_a_right_and_a_wrong_refused_edit_of_one_file_fall_together() {
    let def = format!("{DEF}#ifdef USE\nUSE(kc)\n#undef USE\n#endif\n");
    let all = "#pragma once\n#include \"kinds.h\"\n\
               namespace legacy { inline int mid() { return tok::kc; } }\n\
               namespace legacy { namespace tok { int pick(); int look(Kind k); } }\nint used();\n";
    let look = "#include \"all.h\"\nnamespace legacy { namespace tok { int look(Kind k) { \
                switch (k) {\n#define TOK(X) case X: return 1 + X;\n#include \"kinds.def\"\n \
                default: return 0; } } } }\n";
    let used = "#include \"all.h\"\nnamespace legacy { namespace tok { int pick() { return 0\n\
                #define USE(X) + X\n#include \"kinds.def\"\n; } } }\n\
                int used() { return legacy::tok::pick(); }\n";
    let main = "#include \"all.h\"\nint main() \
                { return legacy::mid() + used() + legacy::tok::look(legacy::tok::kc); }\n";
    let files = [
        ("dep/dep.h", DEP),
        ("kinds.def", &*def),
        ("kinds.h", KINDS),
        ("all.h", all),
        ("look.cpp", look),
        ("used.cpp", used),
    ];
    let stays = [
        "diagnostic: legacy::mid()",
        "diagnostic: use of undeclared identifier 'ka': all of look.cpp; \
         diagnostic: use of undeclared identifier 'kc': all of used.cpp: \
         legacy::tok::look(legacy::tok::Kind); legacy::tok::pick()",
    ];
    patches("again-limit", main, &files, 7, ("base_verified", 5, &stays, &[]));
}

/// A KNOWN LIMIT, not wanted behaviour. After `first` has to stay, `m.cpp` is
/// rejected for `near` and for the list in `far`. The second try of the edit in
/// `near` cures that place, but not the reader. It harms none either, so it is
/// kept. Now `near` is no cause any more, and the error that is left names no
/// function, so all that `m.cpp` reads stays. Without the second try only `near`
/// would stay, and `far` would move. A possible cure is to keep such a try only
/// if a reader accepts it that rejected the control.
#[test]
fn limit_a_second_try_that_cures_no_reader_hides_what_has_to_stay() {
    let def = "#ifndef TOK\n#define TOK(X)\n#endif\nTOK(ka)\nTOK(kb)\n#undef TOK\n";
    let kinds = KINDS.replacen("namespace", "#define ID(X) X\nnamespace", 1);
    let all = "#pragma once\n#include \"kinds.h\"\n\
               namespace legacy { inline int first() { return ID(tok::ka); } }\n\
               namespace legacy { namespace tok { inline int near() { return ka; } } }\n\
               namespace legacy { inline int far() { using namespace tok; int s = 0;\n\
               #define TOK(X) s += X + sizeof(#X);\n#include \"kinds.def\"\n return s; } }\n";
    let main = "#include \"all.h\"\nint main() \
                { return legacy::tok::near() + legacy::far() + legacy::first(); }\n";
    let files = [
        ("dep/dep.h", DEP),
        ("kinds.def", def),
        ("kinds.h", &*kinds),
        ("all.h", all),
        ("b.cpp", "#include \"kinds.h\"\n"),
    ];
    let stays = [
        "diagnostic: legacy::first()",
        "diagnostic: use of undeclared identifier 'ka': all that m.cpp reads: \
         legacy::far(); legacy::tok::near()",
    ];
    patches("again-limit-reader", main, &files, 7, ("base_verified", 6, &stays, &[]));
}

/// A KNOWN LIMIT, not wanted behaviour: the same in a source of its own. All of
/// it stays, and only `spare` moves. Without the second try `far` would move too.
#[test]
fn limit_a_second_try_that_cures_no_reader_hides_what_has_to_stay_in_a_source() {
    let all = "#pragma once\n#include \"kinds.h\"\n\
               namespace app { using legacy::tok::ka; inline int used() { return ka; } }\n\
               namespace legacy { int far(tok::Kind k); }\n\
               namespace legacy { namespace tok { int near(); } }\n\
               namespace legacy { struct First { int m() { return tok::kb; } }; }\n\
               namespace legacy { inline int spare(int x) { return x; } }\n";
    let source = "#include \"all.h\"\n\
                  namespace legacy { int far(tok::Kind k) { using namespace tok; switch (k) {\n\
                  #define TOK(X) case X: return 2 + X;\n#include \"kinds.def\"\n \
                  default: return 0; } } }\n\
                  namespace legacy { namespace tok { int near() { return kb; } } }\n";
    let main = "#include \"all.h\"\nint main() \
                { return app::used() + legacy::far(legacy::tok::kb) + legacy::tok::near() \
                + legacy::First().m() + legacy::spare(1); }\n";
    let files = [
        ("dep/dep.h", DEP),
        ("kinds.def", DEF),
        ("kinds.h", KINDS),
        ("all.h", all),
        ("a.cpp", source),
    ];
    let stays = [
        "diagnostic: legacy::First",
        "diagnostic: use of undeclared identifier 'ka': all of a.cpp: \
         legacy::far(legacy::tok::Kind); legacy::tok::near()",
    ];
    let end = ("refusal_free", 6, &stays[..], &["all.h", "m.cpp"][..]);
    for (_, patch) in patches("again-limit-source", main, &files, 6, end) {
        assert!(patch.contains("+namespace acme { inline int spare(int x)"), "{patch}");
    }
}

/// The same text is refused in `d0.def` and right in `h0.h`, so a refusal is
/// for a place and not only for a text: `u2` moves.
#[test]
fn a_text_that_was_refused_at_one_place_is_written_at_another() {
    let main = r#"#include "h0.h"
namespace legacy {  int u6(){ int n=0; using namespace legacy::tok;
#define F(X) n=n*3+(X);
#include "d0.def"
#undef F
return n%50; } }
namespace legacy { inline int other(int x){return x;} }
int got_r(); int got_s();
int main(){ return legacy::other(::legacy::tok::u1()+::legacy::u6()+got_r()*3+got_s())%200; }
"#;
    let files = [
        (
            "dep/dep.h",
            r"#pragma once
namespace legacy { int unrelated(); }
namespace acme { constexpr int k0a=40;constexpr int k0b=41;constexpr int k0c=42; }
",
        ),
        (
            "d0.def",
            r"F(k0a)
F(k0b)
F(k0c)
",
        ),
        (
            "h0.h",
            r#"#pragma once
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
"#,
        ),
        (
            "h1.h",
            r#"#pragma once
#include "h0.h"
namespace legacy { inline int u3(char (&)[ID(tok::k0c)+3]){ return 3; } }
namespace legacy::in { using namespace ::legacy::tok; inline int u4(){ int n=0;
#define F(X) n=n*3+(X);
#include "d0.def"
#undef F
return n%50; } }
"#,
        ),
        (
            "r.cpp",
            r#"#include "h0.h"
#include "h1.h"
namespace legacy { int u5(char (&)[tok::k0a+3]){ return 5; } }
int got_r(){ return ::legacy::tok::u1()+::legacy::in::u4(); }
"#,
        ),
        (
            "s.cpp",
            r#"#include "h0.h"
#include "h1.h"
namespace legacy { constexpr int u7=LEN(tok::k0b)%16; }
int got_s(){ return ::legacy::u7+::legacy::tok::u1()+::legacy::in::u4(); }
"#,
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
