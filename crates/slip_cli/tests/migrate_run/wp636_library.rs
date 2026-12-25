//! WP-636. One test file reads a read-only library header that keeps the old
//! namespace, and verify cannot answer for that file. No edit of the owned
//! files is the cause. The program has three such causes, so that it says
//! something of the shape and not of one cause.
use super::wp438_judge::{run_configured, run_with_standard};
use super::wp463_ladders::rows;
use super::wp636_stays::{answered, causes, control, gccs, same_value};
use super::*;
use std::collections::BTreeSet;

const MAIN: &str = "#include \"a.h\"\n#include \"b.h\"\nint t();
int main() { return legacy::f() + legacy::g() + t(); }\n";
const A_H: &str = "#pragma once\nnamespace legacy { int f(); }\n";
const A: &str = "#include \"a.h\"\nnamespace legacy { int f() { return 3; } }\n";
const B_H: &str = "#pragma once\nnamespace legacy { int g(); }\n";
const B: &str = "#include \"a.h\"\n#include \"b.h\"
namespace legacy { int g() { return f() + 1; } }\n";

/// The include is skipped: the command has `-DLIB_RTTI=0`.
const SKIPPED: &str = "#if LIB_RTTI\n#include <typeinfo>\n#endif\n";
const ARRAY: &str = "inline int cells(int n) { int a[n]; a[0] = n; return a[0]; }\n";
const CLOSURE: &str = "enum Lib { lib_size = sizeof([] { return 1; }) };\n";

struct Then<'a> {
    stop: &'a str,
    /// The cause of each stay.
    stays: &'a [&'a str],
    moves: &'a [&'a str],
}

/// `cause` is in the library's header. The test file uses the library and its
/// own function and, if `shared`, a function that the other files have too.
fn check(name: &str, cause: &str, shared: bool, then: &Then) {
    let lib =
        format!("#pragma once\n{cause}namespace legacy {{ inline int lib() {{ return 5; }} }}\n");
    let (include, value) = if shared { ("#include \"a.h\"\n", "f() - 1") } else { ("", "2") };
    let test = format!(
        "#include \"dep/lib.h\"\n{include}namespace legacy {{ static int q() {{
return lib() + {value}; }} }}\nint t() {{ return legacy::q(); }}\n"
    );
    let files = [
        ("dep/lib.h", &*lib),
        ("a.h", A_H),
        ("a.cpp", A),
        ("b.h", B_H),
        ("b.cpp", B),
        ("t.cpp", &test),
    ];
    for standard in ["c++20", "c++23"] {
        let tag = format!("wp636-library-{name}-{shared}-{standard}");
        let root = test_root(&tag);
        let options = ["--judged-control"];
        let summary = run_configured(&root, "", MAIN, "", &files, &options, |db| {
            let raw = fs::read_to_string(db).unwrap();
            let flags = format!("\"-std={standard}\", \"-DLIB_RTTI=0\"");
            fs::write(db, raw.replace("\"-std=c++20\"", &flags)).unwrap();
        });
        assert_eq!(causes(&root, &summary), then.stays, "{tag}");
        assert_eq!(get_str(&summary, "stop_reason"), Some(then.stop), "{tag}: {summary:?}");
        let census = get_field(&summary, "stayer_census").unwrap();
        let stay = census.get("rows").and_then(Value::as_array).unwrap();
        let stay: BTreeSet<_> = stay.iter().map(|row| get_str(row, "name").unwrap()).collect();
        let all = BTreeSet::from(["legacy::f()", "legacy::g()", "legacy::q()"]);
        let moves: Vec<_> = all.difference(&stay).copied().collect();
        assert_eq!(moves, then.moves, "{tag}");
        assert_eq!(get_u64(census, "movers"), Some(moves.len() as u64), "{tag}");
        assert_eq!(get_u64(control(&summary), "judgments"), Some(1), "{tag}");
        same_value(standard, &root, &summary, 14);
    }
}

/// A skipped header of the system is no question to a file (WP-242), whether the
/// file uses a function of a shared header or not. So nothing stays for it, and
/// all three functions move.
#[test]
fn wp636_nothing_stays_for_a_skipped_include_of_a_system_header() {
    let then = Then {
        stop: "refusal_free",
        stays: &[],
        moves: &["legacy::f()", "legacy::g()", "legacy::q()"],
    };
    check("skipped", SKIPPED, false, &then);
    check("skipped", SKIPPED, true, &then);
}

/// The header has something without a digest, before the edits as after them.
/// All that the file reads stays, so its input does not change, and it is
/// `unchanged` (WP-623). What the file does not read is published.
#[test]
fn wp636_a_library_without_a_digest_holds_back_only_what_its_reader_reads() {
    for (name, cause, [own, shared]) in [
        (
            "array",
            ARRAY,
            [
                "unsupported TypeView/VariableArray: all that t.cpp reads: legacy::q()",
                "unsupported TypeView/VariableArray: all that t.cpp reads: legacy::f(); legacy::q()",
            ],
        ),
        (
            "closure",
            CLOSURE,
            [
                "unsupported local/closure-owner: all that t.cpp reads: legacy::q()",
                "unsupported local/closure-owner: all that t.cpp reads: legacy::f(); legacy::q()",
            ],
        ),
    ] {
        let then = |stays, moves| Then { stop: "refusal_free", stays, moves };
        let (own, shared) = ([own], [shared]);
        check(name, cause, false, &then(&own, &["legacy::f()", "legacy::g()"]));
        check(name, cause, true, &then(&shared, &["legacy::g()"]));
    }
}

/// The file compares two pairs, and the class stays while its `operator==`
/// moves. A deduction in `<utility>` has no digest in either image, but the
/// difference is what rejects the file. Its own movers stay, and `h` of the
/// header that it reads moves.
#[test]
fn wp636_a_file_with_a_difference_stays_before_all_that_it_reads() {
    let h = "#pragma once\nnamespace legacy { inline int h() { return 1; } }\n";
    let main = "#include <utility>\n#include \"h.h\"
namespace base { struct B { int k = 0; };
inline bool operator==(const B &, const B &) { return true; } }
namespace legacy {
struct Arg : base::B { int v = 0; void print() const; };
inline bool operator==(const Arg &a, const Arg &b) { return a.k == b.k && a.v == b.v; }
void show(const Arg &a) { if (false) a.print(); }
bool right() { Arg a, b; a.v = 1; b.v = 2;
return !(std::make_pair(a, 1) == std::make_pair(b, 1)); }
}
int main() { return legacy::right() ? 6 + legacy::h() : 50; }\n";
    for standard in ["c++20", "c++23"] {
        let root = test_root(&format!("wp636-difference-{standard}"));
        let options = ["--judged-control"];
        let files = [("h.h", h)];
        let summary = run_with_standard(&root, "", main, "", &files, &options, standard);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
        let [stay] = &causes(&root, &summary)[..] else { panic!("{summary:?}") };
        assert!(stay.starts_with("finding: DerivedChanged: all of m.cpp: "), "{stay}");
        assert!(!stay.contains("legacy::h()"), "{stay}");
        let census = get_field(&summary, "stayer_census").unwrap();
        assert_eq!(get_u64(census, "movers"), Some(1));
        same_value(standard, &root, &summary, 7);
    }
}

/// Which commands of the database have `-DLIB_OWN=1` and not `-DLIB_OWN=0`.
#[derive(Clone, Copy, PartialEq)]
enum LibOwn {
    None,
    /// A second one of `t.cpp`.
    TestTwice,
    All,
    /// One of a file outside the owned tree, which the run does not select.
    /// An owned file that no selected command reads stops the run before,
    /// with `closure_gap`.
    NotSelected,
}

const ENGINE: &[&str] = &["--judged-control"];
const LADDERS: &[&str] = &["--site-ladders", "--judge-rounds", "20"];
const LIB_STANDARDS: [&str; 2] = ["c++20", "c++23"];

/// A program whose read-only library has an optional part, behind an include of
/// an owned file: `include` is what `t.cpp` reads besides, and `q()` returns
/// `call`. With the part, `lib` finds the function of the library while `b.h`
/// opens the old namespace, and another one when it does not.
fn optional_part(
    tag: &str,
    (include, call): (&str, &str),
    lib_own: LibOwn,
    options: &[&str],
    standard: &str,
) -> (case_scratch::Scratch, Value) {
    let lib = "#pragma once\nnamespace legacy { inline int g(...) { return 40; } }
#if LIB_OWN\n#include \"../b.h\"\nnamespace legacy { inline int lib() { return g(1) - 2; } }
#else\nnamespace legacy { inline int lib() { return 5; } }\n#endif\n";
    let test = format!(
        "#include \"dep/lib.h\"\n{include}namespace legacy {{ static int q() {{ return {call}; }} }}
int t() {{ return legacy::q(); }}\n"
    );
    let files = [
        ("dep/lib.h", lib),
        ("a.h", "#pragma once\nnamespace legacy { int f(); }\n"),
        ("a.cpp", "#include \"a.h\"\nnamespace legacy { int f() { return 0; } }\n"),
        ("b.h", "#pragma once\nnamespace legacy { int g(int); }\n"),
        ("b.cpp", "#include \"b.h\"\nnamespace legacy { int g(int) { return 7; } }\n"),
        ("t.cpp", &test),
    ];
    let main = "#include \"b.h\"\nint t();\nint main() { return legacy::g(1) + t(); }\n";
    let root = test_root(&format!("wp636-library-{tag}-{standard}"));
    let other = root.join("ext/t2.cpp");
    if lib_own == LibOwn::NotSelected {
        fs::create_dir(other.parent().unwrap()).unwrap();
        let other_text = "#include \"../src/dep/lib.h\"\nint t2() { return legacy::lib(); }\n";
        fs::write(&other, other_text).unwrap();
    }
    let summary = run_configured(&root, "", main, "", &files, options, |db| {
        let raw = fs::read_to_string(db).unwrap();
        let with = |entry: &str, value: u8| {
            let flags = format!("\"-std={standard}\", \"-DLIB_OWN={value}\"");
            entry.replace("\"-std=c++20\"", &flags)
        };
        let entries = raw.lines().filter(|line| line.contains("\"file\""));
        let entries: Vec<_> = entries.map(|line| line.trim_end_matches(',')).collect();
        let first = u8::from(lib_own == LibOwn::All);
        let mut all: Vec<_> = entries.iter().map(|entry| with(entry, first)).collect();
        let test = entries.iter().find(|entry| entry.contains("/t.cpp\"")).unwrap();
        match lib_own {
            LibOwn::None | LibOwn::All => {}
            LibOwn::TestTwice => all.push(with(test, 1)),
            LibOwn::NotSelected => {
                let src = root.join("src/t.cpp");
                let other = other.to_str().unwrap();
                all.push(with(&test.replace(src.to_str().unwrap(), other), 1));
            }
        }
        fs::write(db, format!("[\n{}\n]\n", all.join(",\n"))).unwrap();
    });
    (root, summary)
}

/// The program returns `values` from the sources and from the published image
/// with `-DLIB_OWN=1`, with each compiler. [`same_value`] has written the image.
fn values_with_the_part(standard: &str, root: &Path, values: [i32; 2]) {
    let [src, image] = ["src", "image"].map(|dir| root.join(dir));
    fs::create_dir(image.join("dep")).unwrap();
    fs::copy(src.join("dep/lib.h"), image.join("dep/lib.h")).unwrap();
    for (dir, value) in [src, image].iter().zip(values) {
        for mut compiler in [oracle::oracle().link()].into_iter().chain(gccs()) {
            compiler.args([&format!("-std={standard}"), "-w", "-DLIB_OWN=1"]);
            compiler.args(["m.cpp", "a.cpp", "b.cpp", "t.cpp"].map(|unit| dir.join(unit)));
            let out = compiler.arg("-o").arg(root.join("with")).output().unwrap();
            assert!(out.status.success(), "{compiler:?}: {out:?}");
            let code = proc::program(root.join("with")).status().unwrap().code();
            assert_eq!(code, Some(value), "{compiler:?}");
        }
    }
}

/// Published, with the skipped include as the only one named, if `listed`, and
/// `stays` as the names that stay.
fn is_published(what: &str, root: &Path, summary: &Value, listed: bool, stays: &[&str]) {
    let text = fs::read_to_string(root.join("stdout")).unwrap();
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{what}: {text}");
    assert!(text.contains("\nworld: closed\n"), "{what}: {text}");
    let said = "closed world: 1 place(s) rest on the declaration (0 skipped group(s), \
                1 skipped include(s))";
    assert_eq!(text.contains(said), listed, "{what}: {text}");
    let named = summary.get("skipped_includes").map_or(&[][..], |s| rows(s, "named"));
    assert_eq!(named.len(), usize::from(listed), "{what}: {named:?}");
    for row in named {
        let ends = |key: &str, end: &str| get_str(row, key).is_some_and(|s| s.ends_with(end));
        assert!(ends("file", "/dep/lib.h") && ends("target", "/src/b.h"), "{what}: {row:?}");
        assert_eq!(get_u64(row, "line"), Some(4), "{what}: {row:?}");
        assert_eq!(get_str(row, "answer"), Some("closed world"), "{what}: {row:?}");
    }
    let census = get_field(summary, "stayer_census").unwrap();
    let kept: Vec<_> = rows(census, "rows").iter().map(|r| get_str(r, "name").unwrap()).collect();
    assert_eq!(kept, stays, "{what}");
    assert_eq!(get_u64(census, "movers"), Some(3 - stays.len() as u64), "{what}: {census:?}");
}

/// The skipped include names an owned file. What `q()` calls stays, so the file
/// holds no moved name, and the judge would accept an image in which `g` moves. A
/// build with `LIB_OWN` would then return 45 and not 12: `lib` finds the function
/// of the library and not that of `b.h`. WP-242 cured it in the open world only:
/// there the include refuses the run whatever stays. In the closed world, the
/// default since WP-710, the image is published and the include is listed:
/// `wp636_known_limit_a_build_the_database_does_not_show_reads_the_librarys_part`.
fn a_skipped_include_publishes_nothing(name: &str, reader: (&str, &str), stays: &[&str]) {
    for standard in LIB_STANDARDS {
        let options = [ENGINE, &["--open-world"]].concat();
        let (root, summary) = optional_part(name, reader, LibOwn::None, &options, standard);
        let first = ["t.cpp: unverified: Indeterminate"];
        answered(&root, &summary, &first, "gate_rejected", stays);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        assert_eq!(patch, "", "{name} {standard}: published");
        assert_eq!(rows(&summary, "changed_files").len(), 0, "{name} {standard}: {summary:?}");
        same_value(standard, &root, &summary, 12);
    }
}

const OWN_READER: (&str, &str) = ("", "lib()");
/// It also calls a function of a shared header.
const SHARED_READER: (&str, &str) = ("#include \"a.h\"\n", "lib() + f()");

#[test]
fn wp636_a_skipped_include_of_an_owned_file_publishes_nothing() {
    let stays = ["unverified: Indeterminate: all of t.cpp: legacy::q()"];
    a_skipped_include_publishes_nothing("owned", OWN_READER, &stays);
}

/// The function of the shared header stays too.
#[test]
fn wp636_a_skipped_include_beside_a_shared_header_publishes_nothing() {
    let stays = [
        "unverified: Indeterminate: all of t.cpp: legacy::q()",
        "unverified: Indeterminate: all that t.cpp reads: legacy::f()",
    ];
    a_skipped_include_publishes_nothing("owned-shared", SHARED_READER, &stays);
}

/// KNOWN LIMIT of the closed world (`spec/migrate.md` §1.1): no command of the
/// database has `LIB_OWN`, so the image is published, and the build that nobody
/// showed returns another value. The run names the include as a place that rests
/// on the declaration.
#[test]
fn wp636_known_limit_a_build_the_database_does_not_show_reads_the_librarys_part() {
    for (name, reader) in [("own", OWN_READER), ("shared", SHARED_READER)] {
        for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
            for standard in LIB_STANDARDS {
                let tag = format!("limit-{name}-{mode}");
                let (root, summary) = optional_part(&tag, reader, LibOwn::None, options, standard);
                is_published(&format!("{tag} {standard}"), &root, &summary, true, &[]);
                same_value(standard, &root, &summary, 12);
                values_with_the_part(standard, &root, [12, 45]);
            }
        }
    }
}

/// The twins of the limit: with the build in the database, beside the other or
/// alone, `g` stays and both builds keep their value.
#[test]
fn wp636_a_build_in_the_database_that_reads_the_librarys_part_keeps_its_value() {
    let builds = [("twice", LibOwn::TestTwice), ("all", LibOwn::All)];
    for (name, lib_own) in builds {
        for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
            for standard in LIB_STANDARDS {
                let tag = format!("shown-{name}-{mode}");
                let (root, summary) = optional_part(&tag, OWN_READER, lib_own, options, standard);
                let listed = lib_own == LibOwn::TestTwice;
                let what = format!("{tag} {standard}");
                is_published(&what, &root, &summary, listed, &["legacy::g(int)"]);
                same_value(standard, &root, &summary, 12);
                values_with_the_part(standard, &root, [12, 12]);
            }
        }
    }
}

/// The build is in the database and the run does not select it: the world is
/// open, also where the closed one is asked for, and nothing is published.
#[test]
fn wp636_a_build_of_the_librarys_part_that_is_not_selected_publishes_nothing() {
    let modes =
        [("engine", ENGINE, "incomplete_verification"), ("ladders", LADDERS, "verify_rejected")];
    for (mode, options, stop) in modes {
        for (world, asked) in [("default", &[][..]), ("closed", &["--closed-world"])] {
            for standard in LIB_STANDARDS {
                let tag = format!("not-selected-{mode}-{world}");
                let options = [options, &["--only", "/src/"], asked].concat();
                let (root, summary) =
                    optional_part(&tag, OWN_READER, LibOwn::NotSelected, &options, standard);
                let what = format!("{tag} {standard}");
                let text = fs::read_to_string(root.join("stdout")).unwrap();
                let said = "\nworld: open; 1 of 5 command(s) of the database not selected, ";
                assert!(text.contains(said), "{what}: {text}");
                assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{what}: {text}");
                let census = get_field(&summary, "stayer_census").unwrap();
                assert_eq!(get_u64(census, "movers"), Some(0), "{what}: {census:?}");
                let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                assert!(patch.is_empty() && rows(&summary, "changed_files").is_empty(), "{what}");
                same_value(standard, &root, &summary, 12);
            }
        }
    }
}

const STREAM_H: &str = "#ifndef DEP_D_H
#define DEP_D_H
#include <type_traits>
#include <utility>
namespace legacy {
struct raw_stream { int n = 0; };
inline raw_stream &operator<<(raw_stream &s, int v) { s.n += v; return s; }
template <typename S, typename T>
std::enable_if_t<!std::is_reference_v<S> && std::is_base_of_v<raw_stream, S>, S &&> operator<<(S &&s, const T &v) {
  s << v;
  return std::move(s);
}
}
#endif
";
/// A printer of another library, which looks for the stream's operator and
/// takes the other branch if it is not viable.
const KIT_H: &str = "#pragma once
#include <utility>
namespace kit {
struct sink { int n = 0; };
struct blocker {};
void operator<<(blocker, blocker);
template <class T, class E = void> struct stream_switch {
  static const T &printable(const T &v) { return v; }
};
template <class T> decltype(auto) printable(const T &v) { return stream_switch<T>::printable(v); }
struct stream_printer {
  template <class T> static auto print(const T &v, sink *s) -> decltype((void)(*s << kit::printable(v))) { *s << kit::printable(v); }
};
struct fallback_printer {
  template <class T> static void print(const T &, sink *s) { s->n += 40; }
};
template <class T, class E, class P, class... Ps> struct find_first : find_first<T, E, Ps...> {};
template <class T, class P, class... Ps>
struct find_first<T, decltype(P::print(std::declval<const T &>(), nullptr)), P, Ps...> { using type = P; };
template <class T> int show(const T &v) {
  sink s;
  find_first<T, void, stream_printer, fallback_printer>::type::print(v, &s);
  return s.n;
}
}
";

const INFO_H: &str = "#pragma once\nnamespace legacy {\nstruct Info {\n  int v;\n};\n}\n";

/// What the printer tries first differs, and a deduction has no digest in
/// either image. The file's own function stays, which cures neither. Then all
/// that the file reads stays, and the file that is independent of it moves.
#[test]
fn wp636_all_that_a_file_reads_stays_last_when_it_has_a_difference() {
    let main = "#include \"dep/d.h\"\n#include \"dep/kit.h\"\n#include \"a.h\"
namespace legacy { static int q() { return kit::show(Info{3}); } }
int main() { return legacy::q(); }\n";
    let other = "namespace legacy { int z() { return 1; } }\n";
    let files = [("dep/d.h", STREAM_H), ("dep/kit.h", KIT_H), ("a.h", INFO_H), ("z.cpp", other)];
    for standard in ["c++17", "c++20", "c++23"] {
        let root = test_root(&format!("wp636-difference-last-{standard}"));
        let options = ["--judged-control"];
        let summary = run_with_standard(&root, "", main, "", &files, &options, standard);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
        let stays = [
            "finding: DerivedChanged: all of m.cpp: legacy::q()",
            "finding: DerivedChanged: all that m.cpp reads: legacy::Info",
        ];
        assert_eq!(causes(&root, &summary), stays);
        let census = get_field(&summary, "stayer_census").unwrap();
        assert_eq!(get_u64(census, "movers"), Some(1));
        same_value(standard, &root, &summary, 40);
    }
}

/// The same two causes in a file that has no moving declaration of its own.
/// All that it reads stays at once, a class that has no part in it too. A
/// class that only another file reads moves.
#[test]
fn wp636_a_class_that_the_rejected_file_does_not_read_moves() {
    let main = "#include \"dep/d.h\"\n#include \"dep/kit.h\"\n#include \"a.h\"\n#include \"b.h\"
int main() { return kit::show(legacy::Info{3}) + legacy::Other{2}.w; }\n";
    let files = [
        ("dep/d.h", STREAM_H),
        ("dep/kit.h", KIT_H),
        ("a.h", INFO_H),
        ("b.h", "#pragma once\nnamespace legacy {\nstruct Other {\n  int w;\n};\n}\n"),
        ("c.h", "#pragma once\nnamespace legacy {\nstruct Third {\n  int t;\n};\n}\n"),
        ("b.cpp", "#include \"c.h\"\nint other() { return legacy::Third{2}.t; }\n"),
    ];
    for standard in ["c++17", "c++20", "c++23"] {
        let root = test_root(&format!("wp636-class-not-read-{standard}"));
        let options = ["--judged-control"];
        let summary = run_with_standard(&root, "", main, "", &files, &options, standard);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
        let cause = "finding: DerivedChanged: all that m.cpp reads: ";
        let stays = causes(&root, &summary);
        assert_eq!(stays, [format!("{cause}legacy::Info; legacy::Other")]);
        let census = get_field(&summary, "stayer_census").unwrap();
        assert_eq!(get_u64(census, "movers"), Some(1));
        same_value(standard, &root, &summary, 42);
    }
}
