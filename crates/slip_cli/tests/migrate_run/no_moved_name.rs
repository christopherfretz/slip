//! A reader that verify leaves to the compiled code and for which the compiler
//! emits nothing that is written with a moved name
//! (`spec/landed/migrate/WP-907.md`).

use super::emitted_images::{Compiler, Ran, clang};
use super::equal_undecided::{
    CAN, Case, ENGINE, LADDERS, NOT_CLOSED, OTHER, VALUES, asking, compilers, dep, left_open,
    moved, value,
};
use super::wp463_ladders::rows;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];
const CLOSED: &str = "--closed-world";
/// How the refusal for a decided row of an instantiation begins.
const DECIDED: &str = "the compiler emits nothing that is written with a moved name, and 1 decided \
                       row(s) of an instantiation differ: `legacy::S<1, acme::X>";

/// A function that moves in is one more that the `<=` of the assertion could
/// find. No code comes of any of it.
const LIB: &str = "#pragma once
namespace legacy { struct Y {}; bool operator<=(Y,Y); }
";
const DECLARATIONS: &str = "#include \"dep/lib.h\"
namespace legacy { struct X {}; bool operator<=(X, X); }
namespace legacy {
template<unsigned N, class T> struct S {
  static_assert(N <= T(~0U), \"small\");
  enum { size = N };
};
}
static_assert(legacy::S<1, unsigned>::size == 1);
";

fn assertion(tag: &str) -> Case {
    let main = format!("{DECLARATIONS}int main() {{ return 0; }}\n");
    Case::new(tag, &[("dep/lib.h", LIB), ("m.cpp", &main)])
}

/// What the summary says of `file`, a reader that only the comparison decides.
fn undecided<'a>(ran: &'a Ran, file: &str) -> &'a Value {
    let of = |row: &&Value| get_str(row, "main").unwrap().ends_with(file);
    let row = rows(&ran.summary, "emitted").iter().find(of);
    row.and_then(|row| get_field(row, "undecided")).unwrap_or_else(|| panic!("{}", ran.said))
}

/// The accepted readers without a moved name are `files`, in the summary and
/// in the output. They are part of those that the comparison decides.
fn unnamed(ran: &Ran, files: &[&str]) {
    let counts = get_field(&ran.summary, "emitted_readers").unwrap();
    let count = |name| get_u64(counts, name).unwrap();
    assert_eq!(count("no_moved_name"), files.len() as u64, "{}: {counts:?}", ran.at);
    assert!(count("decided_by_compiler") >= count("no_moved_name"), "{}: {counts:?}", ran.at);
    let sum = ["decided_by_records", "accepted_undecided", "refused"].map(count);
    assert_eq!(sum.iter().sum::<u64>(), count("readers"), "{}: {counts:?}", ran.at);
    let src = ran.root.join("src");
    let mains: Vec<_> = files.iter().map(|f| src.join(f).display().to_string()).collect();
    assert_eq!(strs(counts, "no_moved_name_readers"), mains, "{}", ran.at);
    let stdout = fs::read_to_string(ran.root.join("stdout")).unwrap();
    let said: Vec<_> = stdout.lines().filter(|l| l.contains("no moved name")).collect();
    let mut want = Vec::new();
    if !mains.is_empty() {
        want.push(format!(
            "accepted by equal code that holds no moved name: {} reader(s)",
            mains.len()
        ));
        want.extend(mains.iter().map(|main| format!("no moved name is emitted: {main}")));
    }
    assert_eq!(said, want, "{}", ran.at);
    for file in files {
        let said = undecided(ran, file);
        assert_eq!(get_field(said, "accepted"), Some(&Value::Bool(true)), "{}", ran.at);
        assert_eq!(get_u64(said, "moved"), Some(0), "{}: {said:?}", ran.at);
        assert!(get_u64(said, "image_files").unwrap() > 0, "{}: {said:?}", ran.at);
    }
}

/// Nothing is published, and no reader is accepted for equal code. The report
/// of the engine says `why`. A ladder run ends with an image that changes
/// nothing here, and its report has no refused reader.
fn stays_refused(ran: &Ran, mode: &str, why: &str) {
    assert_eq!(ran.patch, "", "{}: {}", ran.at, ran.said);
    assert_eq!(get_str(&ran.summary, "stop_reason"), Some("base_verified"), "{}", ran.at);
    unnamed(ran, &[]);
    if mode == ENGINE {
        left_open(ran, why);
    } else {
        assert!(rows(&ran.summary, "unconfirmed").is_empty(), "{}: {}", ran.at, ran.said);
    }
}

/// Runs `check` for each standard and mode with each compiler of
/// [`compilers`].
fn each(mut check: impl FnMut(&Compiler, &str, &str)) {
    for compiler in compilers() {
        for standard in STANDARDS {
            for mode in [ENGINE, LADDERS] {
                check(&compiler, standard, mode);
            }
        }
    }
}

/// §1: every instantiation is what it was and the code is equal, so all three
/// declarations move.
#[test]
fn wp907_an_assertion_whose_candidates_moved_is_published() {
    each(|compiler, standard, mode| {
        let ran = assertion("assertion").run(compiler, standard, &[mode, CLOSED]);
        moved(&ran, compiler, standard, [0, 0]);
        unnamed(&ran, &["m.cpp"]);
        let stdout = fs::read_to_string(ran.root.join("stdout")).unwrap();
        assert!(stdout.contains(" 3 movers, 0 stayers,"), "{}: {stdout}", ran.at);
        let said = undecided(&ran, "/m.cpp");
        let mut listed: Vec<_> =
            rows(said, "differing").iter().map(|row| get_str(row, "row").unwrap()).collect();
        listed.sort_unstable();
        assert_eq!(listed, ["changed", "removed+added"], "{}", ran.at);
    });
}

/// §1: without a closed world, without a comparison, and where a row is to be
/// wholly in compiled code, the reader stays refused as one with a moved name.
#[test]
fn wp907_stays_refused_without_the_comparison_in_a_closed_world() {
    let absent = Compiler { path: "/nowhere/bin/clang++-19".into(), ..clang() };
    let missing = format!("--allow-not-compiled={}", absent.path.display());
    each(|compiler, standard, mode| {
        let run = |compiler, options: &[&str]| {
            assertion("refused").run(compiler, standard, &[&[mode], options].concat())
        };
        stays_refused(&run(compiler, &[]), mode, NOT_CLOSED);
        let unseen = "--hold-unseen-rows: 2 row(s) that differ are not wholly in code";
        stays_refused(&run(compiler, &[CLOSED, "--hold-unseen-rows"]), mode, unseen);
        if compiler.name == "clang" {
            let ran = run(compiler, &[CLOSED, "--records-only"]);
            assert_eq!(ran.patch, "", "{}: {}", ran.at, ran.said);
            let counts = get_field(&ran.summary, "emitted_readers").unwrap();
            let of_compiler = ["decided_by_compiler", "no_moved_name"].map(|n| get_u64(counts, n));
            assert_eq!(of_compiler, [Some(0), None], "{}: {counts:?}", ran.at);
            stays_refused(&run(&absent, &[CLOSED, &missing]), mode, "is not on this machine");
        }
    });
}

/// §1: a value that the move changes is in the code, whether or not that code
/// holds a moved name. Clang does not change it.
#[test]
fn wp907_a_value_that_the_compiler_changes_is_refused() {
    let rest = "int main() { char a[ASK]; return sizeof a; }\n";
    each(|compiler, standard, mode| {
        let case = asking("unnamed-value", "k", "", VALUES, rest);
        let ran = case.run(compiler, standard, &[mode, CLOSED]);
        if compiler.name == "clang" {
            moved(&ran, compiler, standard, [7, 7]);
            unnamed(&ran, &["m.cpp"]);
        } else {
            left_open(&ran, OTHER);
            unnamed(&ran, &[]);
        }
    });
}

/// The template operator moves to the class that the assertion compares with,
/// and argument-dependent lookup finds it there. Both operators say `true`.
fn another_callee(tag: &str, more: &str, value: &str) -> Case {
    let dep = "#pragma once
namespace acme { struct X { constexpr explicit X(unsigned) {} }; constexpr bool operator<=(long, X) { return true; } }
";
    let main = format!(
        "#include \"dep/lib.h\"
namespace legacy {{
template<unsigned N, class T> struct S {{
  static_assert(N <= T(~0U), \"small\");
  enum {{ size = N }};
}};
}}
namespace legacy {{ template<class T> constexpr bool operator<=(unsigned, T) {{ return true; }} }}
{more}static_assert(legacy::S<1, acme::X>::size == 1);
int main() {{ return {value}; }}
"
    );
    Case::with_policy(tag, "stay legacy::S\n", &[("dep/lib.h", dep), ("m.cpp", &main)])
}

/// §1 rule 1: the record says that another function is called, and no code
/// shows it.
#[test]
fn wp907_another_callee_in_an_assertion_stays_refused() {
    each(|compiler, standard, mode| {
        let ran = another_callee("callee", "", "0").run(compiler, standard, &[mode, CLOSED]);
        stays_refused(&ran, mode, DECIDED);
    });
}

/// §4, KNOWN WRONG and older than this rule: with any emitted function that
/// moves beside it the same assertion calls the other operator after the move
/// and is published. The program returns what it did.
#[test]
fn known_wrong_wp907_another_callee_beside_a_moved_name_is_published() {
    let more = "namespace legacy { int emitted() { return 0; } }\n";
    each(|compiler, standard, mode| {
        let case = another_callee("callee-beside", more, "legacy::emitted()");
        let ran = case.run(compiler, standard, &[mode, CLOSED]);
        moved(&ran, compiler, standard, [0, 0]);
        unnamed(&ran, &[]);
        let said = undecided(&ran, "/m.cpp");
        let [row] = rows(said, "differing") else { panic!("{}: {said:?}", ran.at) };
        assert_eq!(get_str(row, "row"), Some("derived_changed"), "{}", ran.at);
        assert!(get_u64(said, "moved").unwrap() > 0, "{}: {said:?}", ran.at);
    });
}

/// §3: `m.cpp` reads the header and emits nothing of it. The value that GCC
/// changes is in the code of `u.cpp`, which refuses the image for it.
#[test]
fn wp907_the_reader_that_emits_the_difference_holds_the_image() {
    let can = CAN.replace("MOVED", "inline int g() { return 0; }");
    let can = can.replace("FIRST", "7").replace("SECOND", "50");
    let ask = "([] { struct L { }; return can<decltype(t), legacy::E, L>(L{}, 0); }())";
    let header =
        format!("#pragma once\n{can}inline int size() {{ char a[{ask}]; return sizeof a; }}\n");
    let user = "#include \"own.h\"\nint user() { return size() + legacy::g(); }\n";
    let main = "#include \"own.h\"\nint user();\nint main() { return user(); }\n";
    let files = [("dep/dep.h", &*dep("k")), ("own.h", &*header), ("u.cpp", user), ("m.cpp", main)];
    each(|compiler, standard, mode| {
        let ran = Case::new("other-emits", &files).run(compiler, standard, &[mode, CLOSED]);
        if compiler.name == "clang" {
            moved(&ran, compiler, standard, [7, 7]);
            unnamed(&ran, &["m.cpp"]);
            return;
        }
        let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}", ran.said) };
        assert!(get_str(reader, "main").unwrap().ends_with("/u.cpp"), "{}", ran.said);
        assert!(get_str(reader, "reason").unwrap().contains(OTHER), "{}", ran.said);
        if ran.patch.is_empty() {
            let src = ran.root.join("src");
            assert_eq!(value(compiler, standard, &src, "-O0"), 7);
        } else {
            moved(&ran, compiler, standard, [7, 7]);
        }
    });
}

/// §1: a file of declarations has no code at all. It is accepted beside the
/// program, which reads nothing that changes.
#[test]
fn wp907_a_reader_that_emits_nothing_is_accepted() {
    let files =
        [("dep/lib.h", LIB), ("only.cpp", DECLARATIONS), ("m.cpp", "int main() { return 0; }\n")];
    each(|compiler, standard, mode| {
        let ran = Case::new("only", &files).run(compiler, standard, &[mode, CLOSED]);
        moved(&ran, compiler, standard, [0, 0]);
        unnamed(&ran, &["only.cpp"]);
    });
}

/// §4, a limit: the front end leaves an assertion on the call of a generic
/// lambda undecided in both images, and such a row is judged as beside a moved
/// name (WP-877). After the move the lambda calls the function that moved. The
/// condition holds for either, or the image would not parse.
#[test]
fn known_limit_wp907_an_undecided_assertion_that_calls_another_function_is_published() {
    let dep = "#pragma once
namespace acme { struct OS {}; template <class T> constexpr int emit(T, long) { return 1; } }
";
    let own = "#pragma once
#include \"dep/w.h\"
namespace legacy { constexpr int emit(acme::OS, int) { return 2; } }
";
    let asks = "static_assert([](auto t) { return emit(t, 0); }(OS()) < 9, \"x\");";
    let main = "#include \"own.h\"\n#include \"dep/t.h\"\nint main() { return 0; }\n";
    for (tag, asks) in [("scope", asks.to_owned()), ("class", format!("struct I {{ {asks} }};"))] {
        let t = format!("#pragma once\n#include \"dep/w.h\"\nnamespace acme {{ {asks} }}\n");
        let files = [("dep/w.h", dep), ("dep/t.h", &*t), ("own.h", own), ("m.cpp", main)];
        each(|compiler, standard, mode| {
            let case = Case::new(&format!("lambda-{tag}"), &files);
            let ran = case.run(compiler, standard, &[mode, CLOSED]);
            moved(&ran, compiler, standard, [0, 0]);
            unnamed(&ran, &["m.cpp"]);
            let said = undecided(&ran, "/m.cpp");
            let [row] = rows(said, "differing") else { panic!("{}: {said:?}", ran.at) };
            assert_eq!(get_str(row, "row"), Some("derived_indeterminate"), "{}", ran.at);
        });
    }
}
