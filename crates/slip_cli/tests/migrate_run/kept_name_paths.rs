//! WP-896 (`spec/landed/migrate/WP-896.md`): a name that keeps its text and that
//! the image refuses is written with the full path of what it bound. Until a
//! judgment puts a failure on the place, nothing is written there.
//!
//! In these programs `app::tok` stays whole and in blocks of its own, so the planner
//! finds one `tok` and keeps the names. `lib::tok` of the read-only header is the
//! second, and `using namespace app;` gets `using namespace ::lib;` beside it.
use super::wp463_ladders::{report, rows};
use super::wp636_stays::same_value;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];

struct Ran {
    root: case_scratch::Scratch,
    summary: Value,
}

/// What a run ends with.
#[derive(Debug, PartialEq)]
struct End<'a> {
    stop: &'a str,
    stayers: Vec<&'a str>,
    plans: usize,
    judgments: u64,
}

impl Ran {
    fn end(&self) -> End<'_> {
        let census = get_field(&self.summary, "stayer_census").unwrap();
        let names = rows(census, "rows").iter().map(|row| get_str(row, "name").unwrap());
        let mut stayers: Vec<_> = names.collect();
        stayers.sort_unstable();
        End {
            stop: get_str(&self.summary, "stop_reason").unwrap(),
            stayers,
            plans: 1 + rows(report(&self.summary), "replans").len(),
            judgments: get_u64(report(&self.summary), "judge_rounds").unwrap(),
        }
    }

    fn patch(&self) -> String {
        fs::read_to_string(self.root.join("final.patch")).unwrap_or_default()
    }
}

/// One run of the judged engine from `app` to `lib`. The files below `dep/` are
/// read-only. The sources and the image return 0 with each compiler.
fn run(tag: &str, files: &[(&str, &str)], policy: &str, standard: &str) -> Ran {
    run_within("40", tag, files, policy, standard)
}

fn run_within(
    rounds: &str,
    tag: &str,
    files: &[(&str, &str)],
    policy: &str,
    standard: &str,
) -> Ran {
    let root = test_root(&format!("kept-name-paths-{tag}-{standard}"));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let source = |name: &&str| Path::new(name).extension().is_some_and(|e| e == "cpp");
    let units: Vec<_> = files.iter().map(|f| f.0).filter(source).collect();
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &units, standard);
    fs::write(root.join("policy"), policy).unwrap();
    let mut command = proc::program(slip_bin());
    command.args(["migrate", "run", "--from", "app", "--to", "lib", "-j", "1"]);
    command.args(["--closed-world", "--judged-control", "--judge-rounds", rounds]);
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
        ("--policy", root.join("policy")),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
        ("--relative-to", src),
        ("--patch", root.join("final.patch")),
    ] {
        command.arg(flag).arg(path);
    }
    let out = command.env("SLIP_HARNESS", "1").output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(0), "{said}\n{}", String::from_utf8_lossy(&out.stderr));
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    same_value(standard, &root, &summary, 0);
    Ran { root, summary }
}

/// The end of a run that publishes with one plan, and the lines it writes.
#[track_caller]
fn published(ran: &Ran, stayers: &[&str], judgments: u64, writes: &[&str]) {
    let stop = "refusal_free";
    let end = End { stop, stayers: stayers.to_vec(), plans: 1, judgments };
    let patch = ran.patch();
    assert_eq!(ran.end(), end, "{patch}");
    for line in writes {
        assert!(patch.contains(&format!("\n+{line}\n")), "{line}\n{patch}");
    }
}

const LIB: &str = "#pragma once\nnamespace lib { namespace tok { struct Present {}; } }\n";
const NO_TOK: &str = "#pragma once\nnamespace lib { struct Present {}; }\n";
const STAY: &str = "stay app::tok::Kind\n";
const KIND: &[&str] = &["app::tok::Kind"];
/// The start of `main.cpp`: `tok::Kind`, which stays, and `other`, which moves.
macro_rules! main_cpp {
    ($($rest:expr),*) => {
        concat!(
            "#include \"dep/lib.h\"\n",
            "namespace app { namespace tok { enum Kind { a, b }; } }\n",
            "namespace app { inline int other() { return 0; } }\n",
            "using namespace app;\n",
            $($rest),*
        )
    };
}
const MAIN: &str = main_cpp!(
    "namespace { struct Scan { tok::Kind k = tok::a; }; }\n",
    "int main() { return Scan().k + app::other(); }\n"
);

/// Both roots have a `tok`. The first image keeps the text and is refused there.
#[test]
fn wp896_a_kept_name_that_both_roots_answer_is_written_with_its_path() {
    for standard in STANDARDS {
        let ran = run("shape", &[("dep/lib.h", LIB), ("main.cpp", MAIN)], STAY, standard);
        published(
            &ran,
            KIND,
            3,
            &[
                "namespace { struct Scan { app::tok::Kind k = app::tok::a; }; }",
                "int main() { return Scan().k + lib::other(); }",
            ],
        );
        let sites: Vec<_> = rows(report(&ran.summary), "sites")
            .iter()
            .filter(|s| get_u64(s, "candidates") == Some(0) && get_u64(s, "rung") != Some(0))
            .map(|s| get_field(s, "classes").unwrap())
            .collect();
        // The two names of `Scan`. Neither counts as a place without a candidate.
        let proposed = Value::Array(vec![Value::Str("proposed".into())]);
        assert_eq!(sites, [&proposed, &proposed]);
        assert_eq!(
            get_field(report(&ran.summary), "no_candidate_by_class").unwrap().get("proposed"),
            None
        );
    }
}

/// The name of a function in both, where the other takes the call as well.
#[test]
fn wp896_a_kept_call_that_both_roots_answer_is_written_with_its_path() {
    let lib =
        "#pragma once\nnamespace lib { namespace tok { inline int get(long) { return 1; } } }\n";
    let main = "#include \"dep/lib.h\"
namespace app { namespace tok { inline int get(int) { return 0; } } }
namespace app { inline int other() { return 0; } }
using namespace app;
int main() { return tok::get(0) + app::other(); }
";
    for standard in STANDARDS {
        let files = [("dep/lib.h", lib), ("main.cpp", main)];
        let ran = run("both", &files, "stay app::tok::get(int)\n", standard);
        let line = "int main() { return app::tok::get(0) + lib::other(); }";
        published(&ran, &["app::tok::get(int)"], 2, &[line]);
    }
}

/// Two readers have the place. One step writes it for both.
#[test]
fn wp896_two_readers_of_a_kept_name_take_one_step() {
    let scan = "#pragma once
namespace app { namespace tok { enum Kind { a, b }; } }
namespace app { inline int other() { return 0; } }
using namespace app;
struct Scan { tok::Kind k = tok::a; };
";
    let (sees, not) = ("#include \"dep/lib.h\"\n#include \"scan.h\"\n", "#include \"scan.h\"\n");
    let main = format!("{sees}int a();\nint main() {{ return a() + Scan().k + app::other(); }}\n");
    // In the second case `a.cpp` has no second `tok`, and only `main.cpp` refuses.
    for (tag, head) in [("two", sees), ("one-of-two", not)] {
        let a = format!("{head}int a() {{ return Scan().k + app::other(); }}\n");
        let files =
            [("dep/lib.h", LIB), ("scan.h", scan), ("a.cpp", a.as_str()), ("main.cpp", &main)];
        for standard in STANDARDS {
            let ran = run(tag, &files, STAY, standard);
            published(&ran, KIND, 3, &["struct Scan { app::tok::Kind k = app::tok::a; };"]);
        }
    }
}

/// No judgment fails at the names, so they keep their text.
#[test]
fn wp896_without_a_failure_a_kept_name_is_not_written() {
    for standard in STANDARDS {
        let ran = run("quiet", &[("dep/lib.h", NO_TOK), ("main.cpp", MAIN)], "", standard);
        published(&ran, &[], 1, &["int main() { return Scan().k + lib::other(); }"]);
        assert!(!ran.patch().contains("+namespace { struct Scan"), "{}", ran.patch());
        // With a failure at one name, the name beside it keeps its text too.
        let main = "#include \"dep/lib.h\"
namespace app { namespace tok { enum Kind { a, b }; } namespace fine { enum Kind { c, d }; } }
namespace app { inline int other() { return 0; } }
using namespace app;
namespace { struct Scan { tok::Kind k = tok::a; fine::Kind l = fine::c; }; }
int main() { return Scan().k + Scan().l + app::other(); }
";
        let files = [("dep/lib.h", LIB), ("main.cpp", main)];
        let ran = run("beside", &files, "stay app::tok::Kind\nstay app::fine::Kind\n", standard);
        let line = "namespace { struct Scan { app::tok::Kind k = app::tok::a; fine::Kind l = fine::c; }; }";
        published(&ran, &["app::fine::Kind", "app::tok::Kind"], 3, &[line]);
    }
}

/// A name in the argument of a macro has no other spelling here, so the image stays
/// refused and the run ends as it did: what the file declares is held.
#[test]
fn wp896_a_kept_name_without_another_spelling_is_held_as_before() {
    // The only such name, and one beside names that have one.
    let alone = (
        "#pragma once\n#define SIZE_OF(x) int(x)\nnamespace lib { namespace tok { enum Kind : char { z }; } }\n",
        main_cpp!(
            "namespace { struct Scan { int k = SIZE_OF(sizeof(tok::Kind)) - 4; }; }\n",
            "int main() { return Scan().k + app::other(); }\n"
        ),
        2,
    );
    let beside = (
        "#pragma once\n#define ID(x) x\nnamespace lib { namespace tok { struct Present {}; } }\n",
        main_cpp!(
            "int main() { tok::Kind k = tok::a; int n = ID(tok::a); return k + n + app::other(); }\n"
        ),
        4,
    );
    for (lib, main, judgments) in [alone, beside] {
        for standard in STANDARDS {
            let ran = run("held", &[("dep/lib.h", lib), ("main.cpp", main)], STAY, standard);
            let stayers = vec!["app::other()", "app::tok::Kind"];
            assert_eq!(ran.end(), End { stop: "base_verified", stayers, plans: 2, judgments });
            assert_eq!(ran.patch(), "");
        }
    }
}

/// A macro writes the target of `L`, so only the hold of `f` cures `L::f`. Its path does
/// not take the judgment that the hold needs, however few there are.
#[test]
fn wp896_the_judgments_that_a_hold_needs_are_left() {
    let main = "#include \"dep/lib.h\"
namespace app::in { inline int f() { return 0; } }
#define NS app::in
namespace L = NS;
int far();
int main() { return L::f() + far(); }
";
    let far = "namespace app::out { inline int moves() { return 0; } }
int far();
int far() { return app::out::moves(); }
";
    let files = [("dep/lib.h", NO_TOK), ("main.cpp", main), ("far.cpp", far)];
    for (rounds, judgments) in [("2", 2), ("3", 3), ("40", 3)] {
        for standard in STANDARDS {
            let ran = run_within(rounds, &format!("left-{rounds}"), &files, "", standard);
            let end =
                End { stop: "refusal_free", stayers: vec!["app::in::f()"], plans: 2, judgments };
            assert_eq!(ran.end(), end, "{rounds}");
            assert!(ran.patch().contains("+int far() { return lib::out::moves(); }"));
        }
    }
}

/// What a path does to a name that was found another way: the same function, type
/// and value. The stayers and the lines written.
#[test]
fn wp896_a_path_names_what_the_kept_text_bound() {
    type Case = (&'static str, &'static str, &'static str, &'static [&'static str], &'static str);
    let cases: [Case; 6] = [
        // No diagnostic: the image called `lib::pick`, which returns 1.
        (
            "namespace lib { inline int pick(int) { return 1; } }",
            "namespace app { inline int pick(long) { return 0; } }
namespace app { inline int other() { return 0; } }
using namespace app;
int main() { return pick(1) + app::other(); }",
            "stay app::pick(long)",
            &["app::pick(long)"],
            "int main() { return app::pick(1) + lib::other(); }",
        ),
        // Found by the argument too. The path has no such lookup.
        (
            "namespace lib { template <class T> int pick(T, int) { return 1; } }",
            "namespace app { struct K {}; inline int pick(K, long) { return 0; } }
namespace app { inline int other() { return 0; } }
using namespace app;
int main() { return pick(K{}, 1) + app::other(); }",
            "stay app::K\nstay app::pick(app::K, long)",
            &["app::K", "app::pick(app::K, long)"],
            "int main() { return app::pick(K{}, 1) + lib::other(); }",
        ),
        // A type and an overload of another size, in an inline namespace.
        (
            "namespace lib { namespace tok { inline namespace v1 { typedef long T; inline char get(int) { return 1; } } } }",
            "namespace app { namespace tok { typedef int T; inline int get(long) { return 0; } } }
namespace app { inline int other() { return 0; } }
using namespace app;
int main() { return int(sizeof(tok::T) + sizeof(tok::get(1))) - 8 + tok::get(1) + app::other(); }",
            "stay app::tok::T\nstay app::tok::get(long)",
            &["app::tok::T", "app::tok::get(long)"],
            "int main() { return int(sizeof(app::tok::T) + sizeof(app::tok::get(1))) - 8 + app::tok::get(1) + lib::other(); }",
        ),
        // In the template arguments of names that move and are written.
        (
            "namespace lib { namespace tok { struct Present {}; } }",
            "namespace app { namespace tok { enum Kind { a, b }; } }
namespace app { template <class T> struct Box { T t; }; template <class T> int size(T t) { return t; } }
using namespace app;
int main() { app::Box<tok::Kind> x{tok::a}; return app::size<tok::Kind>(x.t); }",
            "stay app::tok::Kind",
            KIND,
            "int main() { lib::Box<app::tok::Kind> x{app::tok::a}; return lib::size<app::tok::Kind>(x.t); }",
        ),
        // The names of declarations and of a directive.
        (
            "namespace lib { namespace tok { struct Present {}; } }",
            "namespace app { namespace tok { enum Kind { a, b }; } }
namespace app { inline int other() { return 0; } }
using namespace app;
using tok::Kind;
int main() { using namespace tok; Kind k = a; return k + app::other(); }",
            "stay app::tok::Kind",
            KIND,
            "using app::tok::Kind;",
        ),
        // Of neither root: the directive brings another `mid` beside the program's own.
        (
            "namespace lib { namespace mid { inline int f() { return 1; } } }",
            "namespace mid { inline int f() { return 0; } }
namespace app { inline int other() { return 0; } }
using namespace app;
int main() { return mid::f() + app::other(); }",
            "",
            &[],
            "int main() { return ::mid::f() + lib::other(); }",
        ),
    ];
    for (n, (lib, main, policy, stayers, line)) in cases.into_iter().enumerate() {
        let lib = format!("#pragma once\n{lib}\n");
        let main = format!("#include \"dep/lib.h\"\n{main}\n");
        for standard in STANDARDS {
            let files = [("dep/lib.h", lib.as_str()), ("main.cpp", &main)];
            let ran = run(&format!("bound-{n}"), &files, &format!("{policy}\n"), standard);
            let judgments = get_u64(report(&ran.summary), "judge_rounds").unwrap();
            assert!(judgments > 1, "case {n}: the first image is refused");
            published(&ran, stayers, judgments, &[line]);
        }
    }
}

/// `ext::a` in `n` functions of `s.h`, which both files read. In the image of `a.cpp`
/// `ext` is ambiguous. `b.cpp` has a second `outer` there, so `outer::ext::a` is
/// ambiguous too. `clash` is a line more for the header of `b.cpp`. With `GONE` no path
/// through `outer` names anything there.
fn many(tag: &str, n: usize, clash: &str, standard: &str) -> Ran {
    let dep =
        "namespace app { }\nnamespace lib { namespace ext { inline int z() { return 9; } } }\n";
    let other = format!("namespace lib {{ namespace outer {{ struct P {{}}; }} }}\n{clash}");
    let mut s = String::from(
        "#pragma once\nnamespace outer { namespace ext { enum E { a = 4 }; } }\nusing namespace outer;\n#ifdef GONE\n#define outer GONE\n#endif\n",
    );
    let mut sum = vec![];
    for i in 0..n {
        s += &format!(
            "namespace app {{ inline int u{i}() {{ return static_cast<int>(ext::a); }} }}\n"
        );
        sum.push(format!("app::u{i}()"));
    }
    let a = format!(
        "#include \"dep/dep.h\"\n#include \"s.h\"\nint a() {{ return {} - {}; }}\n",
        sum.join(" + "),
        4 * n
    );
    let b = "#include \"dep/other.h\"\n#include \"s.h\"\nint b() { return app::u0() - 4; }\n";
    let main = "namespace app { inline int unrelated() { return 0; } }\nint a();\nint b();\nint main() { return a() + b() + app::unrelated(); }\n";
    let files = [
        ("dep/dep.h", dep),
        ("dep/other.h", other.as_str()),
        ("s.h", &s),
        ("a.cpp", &a),
        ("b.cpp", b),
        ("m.cpp", main),
    ];
    run(tag, &files, "", standard)
}

/// The uses of one name step together, so 24 of them take the judgments of one. Each
/// for itself, they took all 40 and the run ended without an image.
#[test]
fn wp896_a_kept_name_in_many_functions_still_publishes() {
    for standard in STANDARDS {
        for n in [1, 24] {
            let ran = many(&format!("many-{n}"), n, "", standard);
            let line =
                "namespace lib { inline int u0() { return static_cast<int>(::outer::ext::a); } }";
            published(&ran, &[], 3, &[line]);
        }
    }
}

/// No spelling is right in both files. The names get their text back, and the run ends
/// as it does without the other spellings: what uses the names stays.
#[test]
fn wp896_a_group_that_no_spelling_cures_ends_as_with_its_text() {
    let mut stayers: Vec<_> = (0..24).map(|i| format!("app::u{i}()")).collect();
    stayers.sort_unstable();
    let stayers: Vec<_> = stayers.iter().map(|s| &**s).collect();
    for standard in STANDARDS {
        let ran = many("no-cure", 24, "#define GONE gone\n", standard);
        let judgments = get_u64(report(&ran.summary), "judge_rounds").unwrap();
        let end = ran.end();
        assert_eq!((end.stop, &end.stayers), ("refusal_free", &stayers), "{end:?}");
        assert!(judgments <= 6, "{end:?}");
        assert!(ran.patch().contains("+namespace lib { inline int unrelated()"), "{}", ran.patch());
    }
}
