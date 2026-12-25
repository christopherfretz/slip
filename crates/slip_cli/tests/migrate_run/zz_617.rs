//! Probes: a right edit that is refused only because a wrong edit of another
//! file broke its reader, and a refused edit that a later plan makes again.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::{report, rows};
use super::wp636_stays::{causes, same_value};
use super::*;

const DEP: &str = "#pragma once\nnamespace legacy { int unrelated(); \
                   namespace tok { enum Kind : unsigned short; } }\n";
const DEF: &str = "#ifndef TOK\n#define TOK(X)\n#endif\nTOK(ka)\nTOK(kb)\nTOK(kc)\n#undef TOK\n";
const KINDS: &str = "#pragma once\n#include \"dep/dep.h\"\n\
                     namespace legacy { namespace tok {\nenum Kind : unsigned short {\n\
                     #define TOK(X) X,\n#include \"kinds.def\"\n  NUM\n};\n} }\n";
/// `look` has to stay. It also names an enumerator itself.
const LOOK: &str = "namespace legacy { namespace tok { inline int look(Kind k) { \
                    if (k == kc) return 9; switch (k) {\n#define TOK(X) case X: return 1 + X;\n\
                    #include \"kinds.def\"\n default: return 0; } } } }\n";

fn run(tag: &str, all: &str, main: &str, standard: &str) -> (case_scratch::Scratch, Value) {
    let root = test_root(&format!("zz-617-{tag}-{standard}"));
    let all = format!("#pragma once\n#include \"kinds.h\"\n{LOOK}{all}");
    let files = [("dep/dep.h", DEP), ("kinds.def", DEF), ("kinds.h", KINDS), ("all.h", &*all)];
    let summary = run_with_standard(&root, "40", main, "", &files, &["--judged-control"], standard);
    (root, summary)
}

/// `main` publishes this after 2 judgments: `look` stays and every `pick` moves
/// with `::legacy::tok::kc`. That edit was refused in the first judgment only
/// because the enumeration did not compile.
#[test]
fn zz_a_right_edit_refused_in_a_broken_reader_is_written_for_the_next_plan() {
    let picks: String =
        (0..8).map(|n| format!("inline int pick{n}() {{ return {n} + tok::kc; }}\n")).collect();
    let calls: Vec<_> = (0..8).map(|n| format!("legacy::pick{n}()")).collect();
    let main = format!(
        "#include \"all.h\"\nint main() {{ return {} + legacy::tok::look(legacy::tok::kb); }}\n",
        calls.join(" + ")
    );
    for standard in ["c++17", "c++20", "c++23"] {
        let (root, summary) =
            run("cascade", &format!("namespace legacy {{\n{picks}}}\n"), &main, standard);
        same_value(standard, &root, &summary, 46);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{standard}");
        let stays = causes(&root, &summary);
        assert_eq!(stays, ["diagnostic: legacy::tok::look(legacy::tok::Kind)"], "{standard}");
    }
}

/// The first spelling of `app`'s declaration is refused at its own place, and
/// the next one is right. `look` stays, and the new plan writes the refused one
/// again.
#[test]
fn zz_a_refused_edit_that_has_a_next_spelling_is_in_no_later_plan() {
    let all = "namespace legacy { struct Base { static int type() { return 7; } }; }\n\
               namespace app { namespace acme { struct tag; } using legacy::Base; }\n";
    let main = "#include \"all.h\"\nint main() { \
                return app::Base::type() + legacy::tok::look(legacy::tok::kb); }\n";
    let (root, summary) = run("again", all, main, "c++20");
    same_value("c++20", &root, &summary, 9);
    let refused: Vec<_> = rows(report(&summary), "blame")
        .iter()
        .filter(|judged| {
            rows(judged, "refutations").iter().any(|r| {
                get_str(r, "blame") == Some("edited")
                    && r.get("evidence")
                        .and_then(|e| get_str(e, "message"))
                        .is_some_and(|m| m == "no member named 'Base' in namespace 'app::acme'")
            })
        })
        .map(|judged| get_u64(judged, "verify_round").unwrap() - (1 << 63))
        .collect();
    assert_eq!(refused.len(), 1, "refused in the judgments {refused:?}");
}

/// Passes, and is the only test that sees the PLACE in the memory's key: with
/// the text alone as the key `u2` stays, since the same text was refused in
/// `d0.def`.
#[test]
fn zz_the_same_text_at_another_place_is_still_written() {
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
    let root = test_root("zz-617-same-text");
    let policy =
        "stay legacy::tok::k0a\nstay legacy::tok::k0b\nstay legacy::tok::k0c\nstay legacy::u3\n";
    let summary =
        run_with_standard(&root, "40", main, policy, &files, &["--judged-control"], "c++20");
    same_value("c++20", &root, &summary, 129);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { inline int u2("), "{patch}");
}
