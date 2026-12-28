//! WP-889 (`spec/landed/migrate/WP-863.md` §6). A finding on a name that no
//! edit wrote, and that finds something else in the image, holds the movers that
//! the name named in the source, and not the moving class around it. Each program
//! returns 0 from the sources and from each published image, with Clang 19, GCC 14,
//! and GCC 13 where it is installed.
use super::wp463_ladders::{report, rows};
use super::wp636_stays::{control, same_value};
use super::*;
use std::collections::BTreeSet;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];

struct Ran {
    files: Vec<(String, String)>,
    summary: Value,
    out: String,
}

/// What a run ends with.
#[derive(Debug, PartialEq)]
struct End<'a> {
    stop: &'a str,
    stayers: Vec<&'a str>,
    plans: usize,
    judgments: u64,
}

fn name(unit: &Value) -> &str {
    get_str(unit, "name").unwrap()
}

impl Ran {
    fn end(&self) -> End<'_> {
        let census = get_field(&self.summary, "stayer_census").unwrap();
        let mut stayers: Vec<_> = rows(census, "rows").iter().map(name).collect();
        stayers.sort_unstable();
        End {
            stop: get_str(&self.summary, "stop_reason").unwrap(),
            stayers,
            plans: 1 + rows(report(&self.summary), "replans").len(),
            judgments: get_u64(report(&self.summary), "judge_rounds").unwrap(),
        }
    }

    /// What each judged stay holds, as `reason: unit`, and how many files it
    /// holds whole.
    fn stays(&self) -> Vec<(Vec<String>, usize)> {
        let stays = rows(control(&self.summary), "stays").iter().map(|stay| {
            let units = rows(stay, "units").iter();
            let mut units: Vec<_> =
                units.map(|u| format!("{}: {}", get_str(u, "reason").unwrap(), name(u))).collect();
            units.sort_unstable();
            (units, rows(stay, "files").len())
        });
        stays.collect()
    }

    /// The state of each hold at the end of the run.
    fn holds(&self) -> Vec<&str> {
        let holds = rows(control(&self.summary), "holds").iter();
        holds.map(|hold| get_str(hold, "state").unwrap()).collect()
    }

    /// `name` stayed for `unit`, which cured nothing. Then it moved again and
    /// `unit` stayed alone, as without the first step. `movers` move.
    fn given_back(&self, name: &str, unit: &str, movers: usize) {
        let steps = [format!("finding_name: {name}"), format!("finding: {unit}")];
        assert_eq!(self.stays(), steps.map(|unit| (vec![unit], 0)), "{}", self.out);
        assert_eq!(self.holds(), ["released", "cleared"], "{}", self.out);
        let end = End { stop: "refusal_free", stayers: vec![unit], plans: 3, judgments: 3 };
        assert_eq!(self.end(), end, "{}", self.out);
        let sides = get_field(&self.summary, "sides").unwrap();
        assert_eq!(rows(sides, "movers").len(), movers, "{}", self.out);
    }

    /// The rows of the first judgment for `reason`: what each is blamed on, and
    /// the source from its place on, up to the end of the line.
    fn first(&self, reason: &str) -> Vec<(&str, &str)> {
        let first = &rows(report(&self.summary), "blame")[0];
        let found = rows(first, "refutations").iter();
        let found = found.filter(|row| get_str(row, "reason") == Some(reason)).map(|row| {
            let (place, key) = match reason {
                "finding" => (get_field(get_field(row, "evidence").unwrap(), "pre"), "offset"),
                _ => (get_field(row, "target"), "lo"),
            };
            let path = get_str(place.unwrap(), "path").unwrap();
            let at = usize::try_from(get_u64(place.unwrap(), key).unwrap()).unwrap();
            let file = self.files.iter().find(|(name, _)| path.ends_with(&format!("/{name}")));
            (get_str(row, "blame").unwrap(), file.unwrap().1[at..].lines().next().unwrap())
        });
        let mut found: Vec<_> = found.collect();
        found.sort_unstable();
        found
    }
}

fn run(tag: &str, dep: &str, main: &str, standard: &str) -> Ran {
    run_files(tag, &[("dep/lib.h", dep), ("main.cpp", main)], standard)
}

/// One run of the engine from `app` to `lib`. `dep/` is read-only.
fn run_files(tag: &str, files: &[(&str, &str)], standard: &str) -> Ran {
    let root = test_root(&format!("finding-names-{tag}-{standard}"));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let units = files.iter().map(|file| file.0);
    let units: Vec<_> =
        units.filter(|name| Path::new(name).extension().is_some_and(|e| e == "cpp")).collect();
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &units, standard);
    let mut command = proc::program(slip_bin());
    command.args(["migrate", "run", "--from", "app", "--to", "lib", "-j", "1"]);
    command.args(["--closed-world", "--judged-control", "--judge-rounds", "40"]);
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
        ("--relative-to", src),
        ("--patch", root.join("final.patch")),
    ] {
        command.arg(flag).arg(path);
    }
    command.env("SLIP_HARNESS", "1").env_remove("SLIP_REQUAL_CENSUS");
    command.env_remove("SLIP_TRIAL_REACH_HOLDS");
    let out = command.output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(0), "{said}\n{}", String::from_utf8_lossy(&out.stderr));
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    same_value(standard, &root, &summary, 0);
    let files = files.iter().map(|&(name, text)| (name.to_owned(), text.to_owned())).collect();
    Ran { files, summary, out: said }
}

const DEP: &str = "#pragma once
namespace lib { inline bool digit(char) { return false; } }
#define FIRST(s) digit((s)[0])
";
const DIGIT: &str = "app::digit(unsigned char)";

/// A class whose member calls `digit`, and one that is tied to it as a friend.
const MAIN: &str = "#include \"dep/lib.h\"
namespace app {
inline bool digit(unsigned char c) { return c >= '0' && c <= '9'; }
struct Diag {
  friend struct Engine;
  int f(const char *s) { return digit(s[0]); }
};
struct Engine { int g(Diag &d) { return d.f(\"7\"); } };
inline int other() { return 0; }
}
int main() {
  app::Diag d;
  return app::Engine().g(d) + app::digit((unsigned char)'7') + app::other() - 2;
}
";

/// `MAIN` with each text replaced by the other. Each is there once.
fn edited(edits: &[(&str, &str)]) -> String {
    edits.iter().fold(MAIN.to_owned(), |text, (old, new)| {
        assert_eq!(text.matches(old).count(), 1, "{old}");
        text.replacen(old, new, 1)
    })
}

/// The mark is on the name in the call, and the finding is blamed on the class.
#[test]
fn wp889_a_finding_on_a_kept_name_holds_the_function_and_not_the_class() {
    for standard in STANDARDS {
        let ran = run("shape", DEP, MAIN, standard);
        assert_eq!(ran.first("finding"), [("unit", "digit(s[0]); }")], "{}", ran.out);
        assert_eq!(ran.first("binding"), [("unedited", "digit(s[0]); }")], "{}", ran.out);
        assert_eq!(ran.stays(), [(vec![format!("finding_name: {DIGIT}")], 0)], "{}", ran.out);
        let end = End { stop: "refusal_free", stayers: vec![DIGIT], plans: 2, judgments: 2 };
        assert_eq!(ran.end(), end, "{}", ran.out);
    }
}

/// No written place names the function.
#[test]
fn wp889_a_function_that_only_kept_names_name_stays_alone() {
    let main = edited(&[(" + app::digit((unsigned char)'7')", ""), ("- 2", "- 1")]);
    for standard in STANDARDS {
        let ran = run("kept", DEP, &main, standard);
        assert_eq!(ran.stays(), [(vec![format!("finding_name: {DIGIT}")], 0)], "{}", ran.out);
        let end = End { stop: "refusal_free", stayers: vec![DIGIT], plans: 2, judgments: 2 };
        assert_eq!(ran.end(), end, "{}", ran.out);
    }
}

/// Findings in two classes: one step holds what both name.
#[test]
fn wp889_one_step_holds_the_names_of_all_findings() {
    const HEX: &str = "app::hex(unsigned char)";
    let dep = DEP
        .replace("return false; } }", "return false; } inline bool hex(char) { return false; } }");
    let hex = "inline bool hex(unsigned char c) { return digit(c) || (c >= 'a' && c <= 'f'); }
struct Lit { int f(const char *s) { return hex(s[0]); } };
inline int other() ";
    let main = edited(&[("inline int other() ", hex), ("- 2", "+ app::Lit().f(\"a\") - 3")]);
    for standard in STANDARDS {
        let ran = run("two", &dep, &main, standard);
        let held = [DIGIT, HEX].map(|name| format!("finding_name: {name}"));
        assert_eq!(ran.stays(), [(held.to_vec(), 0)], "{}", ran.out);
        let end = End { stop: "refusal_free", stayers: vec![DIGIT, HEX], plans: 2, judgments: 2 };
        assert_eq!(ran.end(), end, "{}", ran.out);
    }
}

/// The macro of the read-only file writes the second name, so no kept place is
/// at that finding's mark, and the class stays for it.
#[test]
fn wp889_a_class_with_a_finding_that_no_kept_name_has_stays_itself() {
    let g = "  int f(const char *s) { return digit(s[0]); }\n  int g(const char *s) { return FIRST(s); }\n";
    let f = "  int f(const char *s) { return digit(s[0]); }\n";
    let main = edited(&[(f, g), ("- 2", "+ d.g(\"7\") - 3")]);
    for standard in STANDARDS {
        let ran = run("macro", DEP, &main, standard);
        // The second finding alone would hold the function.
        let found = [("unit", "FIRST(s); }"), ("unit", "digit(s[0]); }")];
        assert_eq!(ran.first("finding"), found, "{}", ran.out);
        let class = vec!["finding: app::Diag".to_owned()];
        let file = [DIGIT, "app::other()"].map(|name| format!("file: {name}")).to_vec();
        assert_eq!(ran.stays(), [(class, 0), (file, 1)], "{}", ran.out);
        let stayers = vec!["app::Diag", "app::Engine", DIGIT, "app::other()"];
        let end = End { stop: "base_verified", stayers, plans: 3, judgments: 3 };
        assert_eq!(ran.end(), end, "{}", ran.out);
    }
}

/// The source calls the overload for `int`. The record of the name has that one
/// alone, so the other overload moves.
#[test]
fn wp889_of_two_overloads_the_one_that_was_called_stays() {
    const INT: &str = "app::digit(int)";
    let int = "inline bool digit(int c) { return c >= '0' && c <= '9'; }\nstruct Diag {";
    let main = edited(&[("struct Diag {", int)]);
    for standard in STANDARDS {
        let ran = run("overloads", DEP, &main, standard);
        assert_eq!(ran.stays(), [(vec![format!("finding_name: {INT}")], 0)], "{}", ran.out);
        let end = End { stop: "refusal_free", stayers: vec![INT], plans: 2, judgments: 2 };
        assert_eq!(ran.end(), end, "{}", ran.out);
    }
}

/// The call finds the same function, and the class that a read-only macro names
/// as its argument is another one. The function is not the cause: the judge has
/// no refuted binding at its name. If it stayed, then the operator that its body
/// uses would no longer be found in the second program, and the whole file would
/// stay.
#[test]
fn wp889_a_name_that_finds_the_same_does_not_stay_for_its_argument() {
    let dep = "#pragma once
struct P { int v; };
struct B { char c[4]; };
namespace lib { struct B { char c[5]; }; }
#define MB() B{}
";
    let main = "#include \"dep/lib.h\"
namespace app {
inline int operator+(const P &a, long b) { return a.v + (int)b; }
template <class T> inline int make(T) { return (int)sizeof(T) + (P{1} + 2L); }
struct U { int f() { return make(MB()); } };
inline int other() { return 0; }
}
int main() { app::U u; return u.f() + app::other() - 7; }
";
    let plain = main.replace("(P{1} + 2L)", "3");
    assert_ne!(plain, main);
    for (tag, main) in [("argument", &*plain), ("argument-operator", main)] {
        for standard in STANDARDS {
            let ran = run(tag, dep, main, standard);
            assert_eq!(ran.first("finding"), [("unit", "make(MB()); } };")], "{}", ran.out);
            assert!(ran.first("binding").is_empty(), "{}", ran.out);
            assert_eq!(ran.stays(), [(vec!["finding: app::U".to_owned()], 0)], "{}", ran.out);
            let end = End { stop: "refusal_free", stayers: vec!["app::U"], plans: 2, judgments: 2 };
            assert_eq!(ran.end(), end, "{tag}: {}", ran.out);
        }
    }
}

/// Two readers are rejected: one for the name, and one for a read-only macro
/// that names what moved. The step for the name answers the first alone, so only
/// its rows are the origin of the hold (`spec/landed/migrate/WP-820.md`).
#[test]
fn wp889_a_held_name_answers_the_readers_whose_finding_is_at_it() {
    let call = "#pragma once\nnamespace app {}\n#define CALL(F) app::F()\n";
    let user = "#include \"dep/call.h\"
namespace app { inline int one() { return 1; } }
int b() { return CALL(one); }
";
    let main = edited(&[("int main() {", "int b();\nint main() {"), ("- 2", "+ b() - 3")]);
    let files =
        [("dep/lib.h", DEP), ("dep/call.h", call), ("main.cpp", &*main), ("user.cpp", user)];
    for standard in STANDARDS {
        let ran = run_files("readers", &files, standard);
        let control = control(&ran.summary);
        let first = &rows(control, "stays")[0];
        let readers = rows(first.get("unpublished").unwrap(), "readers").len();
        assert_eq!(readers, 2, "{}", ran.out);
        // The row of the binding names no reader. The place is what counts.
        let binding = rows(&rows(report(&ran.summary), "blame")[0], "refutations").iter();
        let binding = binding.filter(|row| get_str(row, "reason") == Some("binding"));
        let binding: Vec<_> = binding.map(|row| row.get("reader")).collect();
        assert_eq!(binding, [Some(&Value::Null)], "{}", ran.out);
        assert_eq!(ran.stays()[0], (vec![format!("finding_name: {DIGIT}")], 0), "{}", ran.out);
        let origin = rows(&rows(control, "holds")[0], "origin").iter();
        let origin: BTreeSet<_> = origin
            .map(|row| get_str(row, "path").unwrap().rsplit_once('/').unwrap().1.to_owned())
            .collect();
        assert_eq!(origin, BTreeSet::from(["main.cpp".to_owned()]), "{control:?}");
        assert_eq!(ran.end().stop, "refusal_free", "{}", ran.out);
    }
}

/// Two causes at one call: what the name finds, and the class of its argument.
/// The name comes first, and then the class around the call. An argument of a
/// moving class is no cause. Without the first step nothing moved.
#[test]
fn wp889_a_call_whose_argument_differs_too_takes_a_second_step() {
    let dep = "#pragma once
struct B { char c[4]; };
namespace lib { struct B { char c[5]; }; template <class T> inline int take(T, char) { return 50; } }
#define MB() B{}
";
    let main = r#"#include "dep/lib.h"
namespace app {
struct Tag { int v = 2; };
template <class T> inline int take(T t, int) { return (int)sizeof(T); }
struct U { int f(const char *s) { return take(MB(), s[0]); } };
struct V { int f(const char *s) { return take(Tag(), s[0]); } };
inline int other() { return 0; }
}
int main() { return app::U().f("7") + app::V().f("7") + app::other() - 8; }
"#;
    for standard in STANDARDS {
        let ran = run("both", dep, main, standard);
        let calls = ["take(MB(), s[0]); } };", "take(Tag(), s[0]); } };"];
        assert_eq!(ran.first("binding"), calls.map(|at| ("unedited", at)), "{}", ran.out);
        assert_eq!(ran.first("finding"), calls.map(|at| ("unit", at)), "{}", ran.out);
        let steps = ["finding_name: app::take", "finding: app::U"];
        assert_eq!(ran.stays(), steps.map(|unit| (vec![unit.to_owned()], 0)), "{}", ran.out);
        let stayers = vec!["app::U", "app::take"];
        let end = End { stop: "refusal_free", stayers, plans: 3, judgments: 3 };
        assert_eq!(ran.end(), end, "{}", ran.out);
    }
}

const CHARS_IN_LIB: &str = "#pragma once
namespace lib {
class StringRef {
  const char *p; unsigned n;
public:
  constexpr StringRef(const char *s) : p(s), n(0) { while (s[n]) ++n; }
  constexpr char operator[](unsigned i) const { return p[i]; }
  constexpr unsigned size() const { return n; }
};
template <class T, unsigned N> struct SmallVector { T v[N]; unsigned n = 0; void push_back(T t) { v[n++] = t; } unsigned size() const { return n; } };
inline bool isDigit(char C) { return C >= 48 && C <= 57; }
inline bool isHexDigit(char C) { return isDigit(C) || (C >= 97 && C <= 102); }
inline bool isAlpha(char C) { return C >= 97 && C <= 122; }
inline bool isAlnum(char C) { return isAlpha(C) || isDigit(C); }
inline char toLower(char C) { return C; }
}
";
const CHARS: &str = "#pragma once
namespace app {
inline bool isASCII(unsigned char c) { return c < 128; }
inline bool isDigit(unsigned char c) { return c >= 48 && c <= 57; }
inline bool isHexDigit(unsigned char c) { return isDigit(c) || (c >= 97 && c <= 102); }
}
";
const CLASSES: &str = r#"#pragma once
#include "dep/lib.h"
namespace app {
class Engine;
class Diag {
  friend class Engine;
  const Engine *E = nullptr;
public:
  int format(const char *DiagStr, const char *DiagEnd, lib::SmallVector<char, 8> &Out) const;
};
class Engine { public: int run(const Diag &D, const char *s) const; };
class Literal { public: int digits(lib::StringRef S) const; };
}
"#;
const FORMAT: &str = r#"#include "charinfo.h"
#include "diag.h"
namespace app {
int Diag::format(const char *DiagStr, const char *DiagEnd, lib::SmallVector<char, 8> &Out) const {
  while (DiagStr != DiagEnd) {
    if (isDigit(DiagStr[0])) Out.push_back(*DiagStr);
    ++DiagStr;
  }
  return Out.size();
}
int Engine::run(const Diag &D, const char *s) const {
  lib::SmallVector<char, 8> Out;
  return D.format(s, s + 3, Out);
}
}
"#;
const DIGITS: &str = r#"#include "charinfo.h"
#include "diag.h"
namespace app {
int Literal::digits(lib::StringRef S) const {
  int n = 0;
  for (unsigned i = 0; i != S.size(); ++i) n += isHexDigit(S[i]);
  return n;
}
}
"#;
const CHARS_MAIN: &str = r#"#include "charinfo.h"
#include "diag.h"
int main() {
  app::Diag D;
  return app::Engine().run(D, "a1b") + app::Literal().digits("1fz") + app::isASCII(1) - 4;
}
"#;

/// The shape that the rule is for: character tests for `unsigned char` move into
/// a namespace that has those for `char` among much else. Members of two moving
/// classes, defined in other files, call them with a `char`: in the namespace,
/// and under a using-directive. The judge refutes the binding at both names.
#[test]
fn wp889_character_tests_stay_and_the_classes_that_call_them_move() {
    const HEX: &str = "app::isHexDigit(unsigned char)";
    const DEC: &str = "app::isDigit(unsigned char)";
    for form in ["namespace", "directive"] {
        let written = |text: &str| {
            let text = text.to_owned();
            if form == "namespace" {
                return text;
            }
            let open = text.replacen("namespace app {", "using namespace app;", 1);
            assert_ne!(open, text);
            open.trim_end().strip_suffix('}').unwrap().to_owned()
        };
        let (format, digits) = (written(FORMAT), written(DIGITS));
        let files = [
            ("dep/lib.h", CHARS_IN_LIB),
            ("charinfo.h", CHARS),
            ("diag.h", CLASSES),
            ("diag.cpp", &*format),
            ("literal.cpp", &*digits),
            ("main.cpp", CHARS_MAIN),
        ];
        for standard in STANDARDS {
            let ran = run_files(&format!("chars-{form}"), &files, standard);
            let calls = ["isDigit(DiagStr[0])) Out.push_back(*DiagStr);", "isHexDigit(S[i]);"];
            assert_eq!(ran.first("binding"), calls.map(|at| ("unedited", at)), "{}", ran.out);
            assert_eq!(ran.first("finding"), calls.map(|at| ("unit", at)), "{}", ran.out);
            let held = [DEC, HEX].map(|name| format!("finding_name: {name}"));
            assert_eq!(ran.stays(), [(held.to_vec(), 0)], "{form}: {}", ran.out);
            let end = End { stop: "refusal_free", stayers: vec![DEC, HEX], plans: 2, judgments: 2 };
            assert_eq!(ran.end(), end, "{form}: {}", ran.out);
        }
    }
}

const PICK_IN_LIB: &str =
    "#pragma once\nnamespace lib { namespace sub { inline int pick(int) { return 50; } } }\n";

/// Without the held overload its using-declaration names nothing that moves with
/// it, and what is around that fails too. The overload moves again, and the image
/// is the one that a run without the first step publishes.
#[test]
fn wp889_a_held_overload_under_a_using_declaration_still_publishes() {
    let main = "#include \"dep/lib.h\"
namespace app {
inline int pick(int) { return 1; }
inline int pick(char) { return 2; }
namespace other_ns { using app::pick; struct W { int f() { return pick('a') + pick(1); } }; }
namespace sub { struct U { int f() { return pick(1); } }; }
inline int other() { return 0; }
}
int main() { app::sub::U u; app::other_ns::W w; return u.f() + w.f() + app::other() - 4; }
";
    for standard in STANDARDS {
        let ran = run("using", PICK_IN_LIB, main, standard);
        ran.given_back("app::pick(int)", "app::sub::U", 5);
    }
}

/// Only the argument differs, and the callee is another one for that. The first
/// class is written by a read-only macro, and the constant is a name.
#[test]
fn wp889_only_the_argument_differs_and_the_class_alone_stays() {
    let dep = "#pragma once
struct B { char c[4]; };
namespace lib { struct B { char c[5]; }; inline int take(B) { return 2; } }
#define MB() B{}
";
    let main = "#include \"dep/lib.h\"
namespace app {
inline int take(::B) { return 1; }
struct U { int f() { return take(MB()); } };
inline int other() { return 0; }
}
int main() { app::U u; return u.f() + app::other() - 1; }
";
    for standard in STANDARDS {
        let ran = run("argument-callee", dep, main, standard);
        ran.given_back("app::take(B)", "app::U", 2);
    }
}

#[test]
fn wp889_a_hidden_argument_name_and_the_class_alone_stays() {
    let dep = "#pragma once
inline constexpr long kD = 1;
namespace lib { inline constexpr int kD = 1; inline int take(int) { return 2; } }
";
    let main = "#include \"dep/lib.h\"
namespace app {
inline int take(long) { return 1; }
struct U { int f() { return take(kD); } };
inline int other() { return 0; }
}
int main() { app::U u; return u.f() + app::other() - 1; }
";
    for standard in STANDARDS {
        let ran = run("argument-name", dep, main, standard);
        ran.given_back("app::take(long)", "app::U", 2);
    }
}

/// A template that moves finds the held function no more, and each template that
/// calls that one would stay after it, one plan for each.
#[test]
fn wp889_a_held_function_does_not_take_the_templates_with_it() {
    let main = "#include \"dep/lib.h\"
namespace app {
inline int pick(int) { return 1; }
template <class T> inline int one(T x) { return pick(x); }
template <class T> inline int two(T x) { return one(x); }
struct V { int f() { return two(1); } };
namespace sub { struct U { int f() { return pick(1); } }; }
inline int other() { return 0; }
}
int main() { app::sub::U u; app::V v; return u.f() + v.f() + app::other() - 2; }
";
    for standard in STANDARDS {
        let ran = run("templates", PICK_IN_LIB, main, standard);
        ran.given_back("app::pick(int)", "app::sub::U", 5);
    }
}

/// `X` stays for a finding that no kept name has, in the step that tries `pick`. The
/// new error is in `one`, which calls `pick`: only the trial can be the cause.
#[test]
fn wp889_a_trial_beside_another_hold_goes_back_for_what_its_users_lose() {
    let dep = format!(
        "{PICK_IN_LIB}struct B {{ char c[4]; }};
namespace lib {{ struct B {{ char c[5]; }}; }}
#define SIZE() sizeof(B)
"
    );
    let main = "#include \"dep/lib.h\"
namespace app {
inline int pick(int) { return 1; }
template <class T> inline int one(T x) { return pick(x); }
template <class T> inline int two(T x) { return one(x); }
struct V { int f() { return two(1); } };
namespace sub { struct U { int f() { return pick(1); } }; }
struct X { int f() { return SIZE(); } };
inline int other() { return 0; }
}
int main() { app::sub::U u; app::V v; app::X x; return u.f() + v.f() + x.f() + app::other() - 6; }
";
    for standard in STANDARDS {
        let ran = run("users", &dep, main, standard);
        let stays = [
            (vec!["finding: app::X".to_owned(), "finding_name: app::pick(int)".to_owned()], 0),
            (vec!["finding: app::sub::U".to_owned()], 0),
        ];
        assert_eq!(ran.stays(), stays, "{}", ran.out);
        assert_eq!(ran.holds(), ["released", "cleared", "cleared"], "{}", ran.out);
        let stayers = vec!["app::X", "app::sub::U"];
        let end = End { stop: "refusal_free", stayers, plans: 3, judgments: 3 };
        assert_eq!(ran.end(), end, "{}", ran.out);
    }
}

/// `X` stays in the same step as `pick`, and its call then finds nothing. That is no
/// reason to give `pick` back. It goes back when the file of `U` stays, and moves: one
/// more than with `U` in the first step.
#[test]
fn wp889_a_row_that_another_hold_can_cause_does_not_end_a_trial() {
    let dep = "#pragma once
namespace lib {
inline int pick(char) { return 50; }
namespace sub { inline int pick(int) { return 53; } }
inline int hid(int) { return 9; }
}
#define HID(s) hid(s)
";
    let main = "#include \"dep/lib.h\"
namespace app {
inline int hid(long) { return 3; }
inline int pick(int) { return 1; }
struct X { int f() { return HID(1); } };
namespace sub { struct U { int f() { return pick(1); } }; }
inline int other() { return 0; }
}
int main() { app::sub::U u; app::X x; return u.f() + x.f() + app::other() - 4; }
";
    for standard in STANDARDS {
        let ran = run("beside", dep, main, standard);
        assert_eq!(ran.stays().len(), 2, "{}", ran.out);
        assert_eq!(ran.holds(), ["released", "cleared", "cleared"], "{}", ran.out);
        let stayers = vec!["app::X", "app::hid(long)", "app::other()", "app::sub::U"];
        let end = End { stop: "refusal_free", stayers, plans: 3, judgments: 3 };
        assert_eq!(ran.end(), end, "{}", ran.out);
    }
}

/// The finding in `Z` is only there when the error in its file is gone. By then `pick`
/// was given back, and it is not tried for `Z` again.
#[test]
fn wp889_a_name_that_was_given_back_is_not_tried_for_another_unit() {
    let dep = format!(
        "{PICK_IN_LIB}struct Tok {{}};
inline int need(Tok) {{ return 1; }}
namespace lib {{ struct Tok {{}}; }}
#define NEED() need(Tok{{}})
"
    );
    let header = "#pragma once
#include \"dep/lib.h\"
namespace app { inline int pick(int) { return 1; } }
";
    let main = "#include \"p.h\"
namespace app {
template <class T> inline int one(T x) { return pick(x); }
struct V { int f() { return one(1); } };
namespace sub { struct U { int f() { return pick(1); } }; }
}
int b();
int main() { app::sub::U u; app::V v; return u.f() + v.f() + b() - 4; }
";
    let second = "#include \"p.h\"
namespace app {
struct E { int f() { return NEED(); } };
namespace sub { struct Z { int f() { return pick(2); } }; }
}
int b() { app::E e; app::sub::Z z; return e.f() + z.f(); }
";
    let files = [("dep/lib.h", &*dep), ("p.h", header), ("main.cpp", main), ("b.cpp", second)];
    for standard in STANDARDS {
        let ran = run_files("again", &files, standard);
        let steps = [
            "finding_name: app::pick(int)",
            "finding: app::sub::U",
            "diagnostic: app::E",
            "finding: app::sub::Z",
        ];
        assert_eq!(ran.stays(), steps.map(|unit| (vec![unit.to_owned()], 0)), "{}", ran.out);
        let stayers = vec!["app::E", "app::sub::U", "app::sub::Z"];
        let end = End { stop: "refusal_free", stayers, plans: 5, judgments: 5 };
        assert_eq!(ran.end(), end, "{}", ran.out);
    }
}

/// The class that declares the function as its friend stays with it. That is one
/// more than the caller alone, so the caller stays at once.
#[test]
fn wp889_a_name_that_keeps_more_back_than_its_class_does_not_stay() {
    let main = "#include \"dep/lib.h\"
namespace app {
inline int pick(int) { return 1; }
struct F { friend int pick(int); int z = 0; };
namespace sub { struct U { int f() { return pick(1); } }; }
inline int other() { return 0; }
}
int main() { app::sub::U u; app::F f; return u.f() + f.z + app::other() - 1; }
";
    for standard in STANDARDS {
        let ran = run("friend", PICK_IN_LIB, main, standard);
        assert_eq!(ran.stays(), [(vec!["finding: app::sub::U".to_owned()], 0)], "{}", ran.out);
        let stayers = vec!["app::sub::U"];
        let end = End { stop: "refusal_free", stayers, plans: 2, judgments: 2 };
        assert_eq!(ran.end(), end, "{}", ran.out);
    }
}

/// The friend of the function would stay with it, and one of two equal
/// using-directives with that. The fold refuses such a plan, so the class stays at
/// once: no plan is spent on the function.
#[test]
fn wp889_a_name_that_the_fold_does_not_let_stay_leaves_its_class() {
    let dep =
        PICK_IN_LIB.replacen("namespace lib", "namespace ext { struct E {}; }\nnamespace lib", 1);
    let main = "#include \"dep/lib.h\"
namespace app { inline int pick(int) { return 1; } }
namespace app { using namespace ::ext; struct F { friend int pick(int); E e; }; }
namespace app { using namespace ::ext; struct T { E e; }; }
namespace app {
namespace sub { struct U { int f() { return pick(1); } }; }
inline int other() { return 0; }
}
int main() { app::sub::U u; return u.f() + app::other() - 1; }
";
    for standard in STANDARDS {
        let ran = run("refused", &dep, main, standard);
        assert_eq!(ran.stays(), [(vec!["finding: app::sub::U".to_owned()], 0)], "{}", ran.out);
        let refused = control(&ran.summary).get("refused_stay");
        assert!(refused.is_none() && ran.holds() == ["cleared"], "{}", ran.out);
        let stayers = vec!["app::sub::U"];
        let end = End { stop: "refusal_free", stayers, plans: 2, judgments: 2 };
        assert_eq!(ran.end(), end, "{}", ran.out);
    }
}

/// The mark is on the name of the macro and not on that of the function in its
/// argument. So no kept name is there, and the class stays.
#[test]
fn limit_wp889_a_call_inside_a_macro_argument_keeps_the_class() {
    let dep =
        "#pragma once\n#define ID(x) x\nnamespace lib { inline int take(int) { return 50; } }\n";
    let main = "#include \"dep/lib.h\"
namespace app {
inline int take(long) { return 1; }
struct U { int f() { return ID(take(1)); } };
inline int other() { return 0; }
}
int main() { app::U u; return u.f() + app::other() - 1; }
";
    for standard in STANDARDS {
        let ran = run("macro-argument", dep, main, standard);
        assert_eq!(ran.first("finding"), [("unit", "ID(take(1)); } };")], "{}", ran.out);
        assert_eq!(ran.stays()[0], (vec!["finding: app::U".to_owned()], 0), "{}", ran.out);
        let end = ran.end();
        assert_eq!(end.stop, "base_verified", "{}", ran.out);
        assert!(end.stayers.contains(&"app::U"), "{}", ran.out);
    }
}
