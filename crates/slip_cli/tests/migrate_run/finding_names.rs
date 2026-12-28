//! WP-889 (`spec/landed/migrate/WP-863.md` §6). A finding on a name that no
//! edit wrote holds the movers that the name named in the source, and not the
//! moving class around it. Each program returns 0 from the sources and from
//! each published image, with Clang 19, GCC 14, and GCC 13 where it is
//! installed.
use super::wp463_ladders::{report, rows};
use super::wp636_stays::{control, same_value};
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];

struct Ran {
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

    /// The findings of the first judgment: what each is blamed on, and the
    /// source from its mark on, up to the end of the line.
    fn found<'a>(&self, main: &'a str) -> Vec<(String, &'a str)> {
        let first = &rows(report(&self.summary), "blame")[0];
        let found = rows(first, "refutations").iter();
        let found = found.filter(|row| get_str(row, "reason") == Some("finding")).map(|row| {
            let pre = get_field(get_field(row, "evidence").unwrap(), "pre").unwrap();
            let at = get_u64(pre, "offset").unwrap() as usize;
            (get_str(row, "blame").unwrap().to_owned(), main[at..].lines().next().unwrap())
        });
        found.collect()
    }
}

/// One run of the engine from `app` to `lib`. `dep/` is read-only.
fn run(tag: &str, dep: &str, main: &str, standard: &str) -> Ran {
    let root = test_root(&format!("finding-names-{tag}-{standard}"));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    fs::write(src.join("dep/lib.h"), dep).unwrap();
    fs::write(src.join("main.cpp"), main).unwrap();
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &["main.cpp"], standard);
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
    Ran { summary, out: said }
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
        assert_eq!(ran.found(MAIN), [("unit".to_owned(), "digit(s[0]); }")], "{}", ran.out);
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
    let dep = DEP
        .replace("return false; } }", "return false; } inline bool hex(char) { return false; } }");
    let hex = "inline bool hex(unsigned char c) { return digit(c) || (c >= 'a' && c <= 'f'); }
struct Lit { int f(const char *s) { return hex(s[0]); } };
inline int other() ";
    let main = edited(&[("inline int other() ", hex), ("- 2", "+ app::Lit().f(\"a\") - 3")]);
    const HEX: &str = "app::hex(unsigned char)";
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
        // The finding at the macro comes first. The other one alone would hold
        // the function.
        let found = [("unit".to_owned(), "FIRST(s); }"), ("unit".to_owned(), "digit(s[0]); }")];
        assert_eq!(ran.found(&main), found, "{}", ran.out);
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
/// as its argument is another one. The function is not the cause. Its own body
/// would no longer build if it stayed, and then the whole file.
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
    for standard in STANDARDS {
        let ran = run("argument", dep, main, standard);
        assert_eq!(ran.found(main), [("unit".to_owned(), "make(MB()); } };")], "{}", ran.out);
        assert_eq!(ran.stays(), [(vec!["finding: app::U".to_owned()], 0)], "{}", ran.out);
        let end = End { stop: "refusal_free", stayers: vec!["app::U"], plans: 2, judgments: 2 };
        assert_eq!(ran.end(), end, "{}", ran.out);
    }
}
