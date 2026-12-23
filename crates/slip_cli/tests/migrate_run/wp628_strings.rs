//! WP-628 (`spec/migrate.md` section 8.4): a published run names every
//! changed stringized macro argument on the console, in `summary.json`, on
//! the end line and in the store.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::rows;
use super::*;
use slip_model::Shard;
use slip_model::container::{Reader, Writer};

/// Every run of this file that writes a summary says the same in all places.
/// `run_slip_env` calls it, so each fixture of the binary is a case.
pub(super) fn assert_places_agree(args: &[OsString], out: &str) {
    let path =
        |flag: &str| args.iter().position(|a| a == flag).map(|at| PathBuf::from(&args[at + 1]));
    let (Some(store), Some(summary)) = (path("--store"), path("--summary")) else { return };
    let summary = json::parse(&fs::read(summary).unwrap()).unwrap();
    let strings = get_field(&summary, "strings").expect("strings");
    assert_eq!(get_field(strings, "unread"), None, "{strings:?}");
    let record = json::parse(&fs::read(store.join("strings.json")).unwrap()).unwrap();
    assert_eq!(get_field(&record, "strings"), Some(strings));
    assert_eq!(get_field(&record, "overlay"), get_field(&summary, "overlay"));
    let listed = rows(strings, "listed");
    let changed = get_u64(strings, "changed").unwrap();
    assert_eq!(listed.len() as u64, changed, "{strings:?}");
    let total: u64 = listed.iter().map(|row| get_u64(row, "count").unwrap()).sum();
    assert_eq!(get_u64(strings, "markers"), Some(total));
    let notes: Vec<_> = out.lines().filter(|line| line.contains(" stringised argument ")).collect();
    let mut expected: Vec<_> = listed
        .iter()
        .take(100)
        .map(|row| {
            format!(
                "note: stringised argument changed {} {} ({})",
                get_str(row, "file").unwrap(),
                get_str(row, "name").unwrap(),
                get_u64(row, "count").unwrap()
            )
        })
        .collect();
    if let more @ 1.. = changed.saturating_sub(100) {
        expected.push(format!("note: stringised argument changed: {more} more"));
    }
    let mut suffix = String::new();
    if changed > 0 {
        write!(suffix, ", strings changed {changed}").unwrap();
    }
    if let Some((n, causes)) = unknown(&summary) {
        let causes: Vec<_> = causes.iter().take(10).map(|(c, n)| format!("{c} {n}")).collect();
        expected.push(format!(
            "note: a changed stringised argument is in no declaration known to hold it: strings of \
             at most {n} declaration(s) not known ({})",
            causes.join(", ")
        ));
        write!(suffix, ", strings of at most {n} declaration(s) not known").unwrap();
    }
    assert_eq!(notes, expected, "{out}");
    let end = out.lines().find(|line| line.contains(" round(s) (")).expect("end line");
    if suffix.is_empty() {
        assert!(!end.contains("strings"), "{end}");
    } else {
        assert!(end.ends_with(&suffix), "{end}");
    }
}

/// `summary.json` lists what a separate `slip verify` of the image lists.
pub(super) fn assert_verify_agrees(tag: &str, summary: &Value, report: &Value) {
    let strings = get_field(summary, "strings").unwrap();
    match get_field(report, "strings") {
        Some(own) => assert_eq!(strings, own, "{tag}"),
        None => {
            assert_eq!(get_u64(strings, "changed"), Some(0), "{tag}: {strings:?}");
            assert_eq!(get_field(strings, "unknown"), None, "{tag}: {strings:?}");
        }
    }
}

/// How many declarations may hold a changed string that is in none of the
/// listed ones, and how many have each cause.
fn unknown(summary: &Value) -> Option<(u64, Vec<(String, u64)>)> {
    let unknown = get_field(get_field(summary, "strings").unwrap(), "unknown")?;
    let causes = rows(unknown, "causes")
        .iter()
        .map(|row| {
            (get_str(row, "cause").unwrap().to_owned(), get_u64(row, "declarations").unwrap())
        })
        .collect();
    Some((get_u64(unknown, "declarations").unwrap(), causes))
}

/// `(declaration, file, count)` of each listed string.
fn named(summary: &Value) -> Vec<(String, String, u64)> {
    rows(get_field(summary, "strings").unwrap(), "listed")
        .iter()
        .map(|row| {
            let file = get_str(row, "file").unwrap();
            (
                get_str(row, "name").unwrap().to_owned(),
                file.rsplit('/').next().unwrap().to_owned(),
                get_u64(row, "count").unwrap(),
            )
        })
        .collect()
}

fn names(expected: &[(&str, &str, u64)]) -> Vec<(String, String, u64)> {
    expected.iter().map(|&(name, file, n)| (name.to_owned(), file.to_owned(), n)).collect()
}

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const LADDERS: &[&str] = &["--site-ladders"];

/// The declarations each program uses. `check` gives 5 more where the text it
/// reads no longer starts as the source spells it.
const API: &str = "#include \"dep/lookup.h\"
#define STR(e) #e
#define CHECK(e) check((e), #e)
namespace legacy::detail {
struct S {};
inline int f(S) { return 0; }
}
inline int check(int v, const char *s) { return s[0] == 'd' ? v : v + 5; }
";

fn run(root: &Path, body: &str, files: &[(&str, &str)], options: &[&str], standard: &str) -> Value {
    run_with_standard(root, "", &format!("{API}{body}"), "", files, options, standard)
}

/// The exit codes of the source and of the published image, the same with
/// clang and gcc.
fn results(root: &Path, units: &[&str], standard: &str) -> (i32, i32) {
    let src = root.join("src");
    let post = root.join("post");
    fs::create_dir_all(post.join("dep")).unwrap();
    for dir in ["", "dep"] {
        for entry in fs::read_dir(src.join(dir)).unwrap().map(Result::unwrap) {
            if entry.file_type().unwrap().is_file() {
                fs::copy(entry.path(), post.join(dir).join(entry.file_name())).unwrap();
            }
        }
    }
    let vfs = json::parse(&fs::read(root.join("vfs.json")).unwrap()).unwrap();
    for directory in rows(&vfs, "roots") {
        let to = Path::new(get_str(directory, "name").unwrap()).strip_prefix(&src).unwrap();
        for file in rows(directory, "contents") {
            let name = post.join(to).join(get_str(file, "name").unwrap());
            fs::copy(get_str(file, "external-contents").unwrap(), name).unwrap();
        }
    }
    let [before, after] = [&src, &post].map(|dir| {
        let codes = [oracle::oracle().link(), proc::program("g++")].map(|mut compiler| {
            let program = root.join("program");
            let output = compiler
                .current_dir(dir)
                .args([&format!("-std={standard}"), "-w"])
                .args(units)
                .arg("-o")
                .arg(&program)
                .output()
                .unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
            proc::program(&program).status().unwrap().code().unwrap()
        });
        assert_eq!(codes[0], codes[1], "{}", dir.display());
        codes[0]
    });
    (before, after)
}

/// Six ways to call the function that reads the text, each with names of its
/// own to move.
const SHAPES: [(&str, &str); 6] = [
    (
        "plain",
        "int read_a(int v, const char *s) { return s[0] == 'd' ? v : v + 1; }
#define A(e) read_a((e), #e)
int plain() { return A(detail::a(detail::A1{})); }
",
    ),
    (
        "local",
        "int read_b(int v, const char *s) { return s[0] == 'd' ? v : v + 1; }
#define B(e) int r = read_b((e), #e)
int local() { B(detail::b(detail::B1{})); return r; }
",
    ),
    (
        "if_init",
        "int read_c(int v, const char *s) { return s[0] == 'd' ? v : v + 1; }
#define C(e) if (int r = read_c((e), #e); r) return r
int if_init() { C(detail::c(detail::C1{})); return 0; }
",
    ),
    (
        "call_operator",
        "struct ReadD { int operator()(int v, const char *s) const { return s[0] == 'd' ? v : v + 1; } };
#define D(e) ReadD()((e), #e)
int call_operator() { return D(detail::d(detail::D1{})); }
",
    ),
    (
        "template_operator",
        "struct ReadE { template <class T> int operator()(T v, const char *s) const { return s[0] == 'd' ? v : v + 1; } };
#define E(e) ReadE()((e), #e)
int template_operator() { return E(detail::e(detail::E1{})); }
",
    ),
    (
        "static_member",
        "struct ReadF { template <class T> static int F(T v, const char *s) { return s[0] == 'd' ? v : v + 1; } };
#define FF(e) ReadF::F((e), #e)
int static_member() { return FF(detail::g(detail::G1{})); }
",
    ),
];

#[test]
fn wp628_a_program_that_reads_the_text_changes_and_the_run_names_each_string() {
    let movers = "namespace legacy::detail {
struct A1 {}; struct B1 {}; struct C1 {}; struct D1 {}; struct E1 {}; struct G1 {};
int a(A1) { return 0; } int b(B1) { return 0; } int c(C1) { return 0; }
int d(D1) { return 0; } int e(E1) { return 0; } int g(G1) { return 0; }
}
";
    // In an ordinary run the front end proves for each shape that no use sees
    // the literal's array type (its WP-5520 and WP-5543 for all but `plain`).
    let shapes: Vec<_> = SHAPES.iter().map(|(name, _)| *name).collect();
    let used: String = SHAPES.iter().map(|(_, text)| *text).collect();
    for standard in STANDARDS {
        for (mode, options) in [("ordinary", &[][..]), ("ladders", LADDERS)] {
            let tag = format!("wp628-text-{mode}-{standard}");
            let root = test_root(&tag);
            let sum = shapes.join("() + ");
            let body = format!("{movers}{used}int main() {{ return {sum}(); }}\n");
            let summary = run(&root, &body, &[], options, standard);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            // Each shape's program counts one when its text changed.
            let n = i32::try_from(shapes.len()).unwrap();
            assert_eq!(results(&root, &["m.cpp"], standard), (0, n), "{tag}");
            let mut expected: Vec<_> = shapes.iter().map(|s| format!("{s}()")).collect();
            expected.sort();
            let expected: Vec<_> = expected.iter().map(|s| (s.as_str(), "m.cpp", 1)).collect();
            assert_eq!(named(&summary), names(&expected), "{tag}");
        }
    }
}

/// A string of its own, to add to a program that takes a path of the driver.
const TEXT: &str = "namespace legacy { struct T {}; inline int t(T) { return 0; } }
#define TEXT(e) keep((e), #e)
inline int keep(int v, const char *) { return v; }
int text() { return TEXT(legacy::t(legacy::T{})); }
";

const CALL: &str = "CHECK(detail::f(detail::S{}))";

/// A program after [`API`], its further files and the strings named.
type Listed<'a> = (&'a str, String, Vec<(&'a str, String)>, &'a [(&'a str, &'a str, u64)]);

/// What a string counts as: once per declaration, with its literals.
#[test]
fn wp628_lists_each_declaration_once_with_its_number_of_literals() {
    let main = |text: &str| text.replace("CALL", CALL);
    let api = format!("#pragma once\n{API}");
    let header = main(&format!("{api}inline int hdr() {{ return CALL; }}\n"));
    let cases: &[Listed<'_>] = &[
        // Two literals of one declaration, on two lines and on one.
        (
            "lines",
            main("int main() {\n  return CALL +\n      CALL;\n}\n"),
            vec![],
            &[("main()", "m.cpp", 2)],
        ),
        ("line", main("int main() { return CALL + CALL; }\n"), vec![], &[("main()", "m.cpp", 2)]),
        (
            "two",
            main("int g() { return CALL; }\nint main() { return CALL + g(); }\n"),
            vec![],
            &[("g()", "m.cpp", 1), ("main()", "m.cpp", 1)],
        ),
        // The outer macro makes the literal, the inner one is spelled in it.
        (
            "nested",
            "#define IN(e) (e)\nint main() { return CHECK(IN(detail::f(detail::S{}))) - 5; }\n"
                .to_owned(),
            vec![],
            &[("main()", "m.cpp", 1)],
        ),
        (
            "passed-on",
            "#define OUT(e) CHECK(e)\nint main() { return OUT(detail::f(detail::S{})); }\n"
                .to_owned(),
            vec![],
            &[("main()", "m.cpp", 1)],
        ),
        (
            "file",
            main("int g();\nint main() { return CALL + g(); }\n"),
            vec![("a.cpp", main(&format!("{API}int g() {{ return CALL; }}\n")))],
            &[("g()", "a.cpp", 1), ("main()", "m.cpp", 1)],
        ),
    ];
    for (mode, options) in [("ordinary", &[][..]), ("ladders", LADDERS)] {
        for (name, body, files, expected) in cases {
            let tag = format!("wp628-list-{name}-{mode}");
            let files: Vec<_> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
            let summary = run(&test_root(&tag), body, &files, options, "c++20");
            assert_eq!(named(&summary), names(expected), "{tag}");
        }
        // One string of a header that three units read.
        let tag = format!("wp628-list-header-{mode}");
        let root = test_root(&tag);
        let units: [(&str, String); 2] = [
            ("a.cpp", "#include \"h.h\"\nint a() { return hdr(); }\n".into()),
            ("b.cpp", "#include \"h.h\"\nint b() { return hdr(); }\n".into()),
        ];
        let summary = run_with_standard(
            &root,
            "",
            "#include \"h.h\"\nint a(); int b();\nint main() { return hdr() + a() + b(); }\n",
            "",
            &[("h.h", &header), (units[0].0, &units[0].1), (units[1].0, &units[1].1)],
            options,
            "c++20",
        );
        assert_eq!(named(&summary), names(&[("hdr()", "h.h", 1)]), "{tag}");
        let row = &rows(get_field(&summary, "strings").unwrap(), "listed")[0];
        assert_eq!(get_u64(row, "observers"), Some(3), "{tag}: {row:?}");
        assert_eq!(results(&root, &["m.cpp", "a.cpp", "b.cpp"], "c++20"), (0, 15), "{tag}");
    }
}

/// Where the literal's length counts, the edit is not made: no string changes
/// and none is named. The other function still moves, but not with ladders
/// where a template deduces `N`: its instance changes, and the file is
/// withdrawn.
#[test]
fn wp628_length_twins_change_nothing_and_name_nothing() {
    for (shape, body) in [
        ("sizeof", "int main() { return int(sizeof(STR(detail::f(detail::S{})))) - 23; }\n"),
        (
            "bound",
            "template <class T, unsigned long N> int len(T v, const char (&)[N]) { return int(N) + v; }
#define LEN(e) len((e), #e)
int main() { return LEN(detail::f(detail::S{})) - 23; }
",
        ),
        (
            "reference",
            "template <class T> int len(const T &t) { return int(sizeof(t)); }
int main() { return len(STR(detail::f(detail::S{}))) - 23; }
",
        ),
    ] {
        let body = format!(
            "namespace legacy::other {{ inline int apart() {{ return 0; }} }}
int moved() {{ return legacy::other::apart(); }}\n{body}"
        );
        for (mode, options) in [("ordinary", &[][..]), ("ladders", LADDERS)] {
            for standard in STANDARDS {
                let tag = format!("wp628-length-{shape}-{mode}-{standard}");
                let root = test_root(&tag);
                let summary = run(&root, &body, &[], options, standard);
                let patch = fs::read_to_string(root.join("final.patch")).unwrap();
                let withdrawn = mode == "ladders" && shape == "bound";
                assert_eq!(!patch.contains("acme::other::apart()"), withdrawn, "{tag}: {patch}");
                assert!(!patch.contains("+int main()"), "{tag}: {patch}");
                assert_eq!(named(&summary), names(&[]), "{tag}");
                assert_eq!(results(&root, &["m.cpp"], standard), (0, 0), "{tag}");
            }
        }
    }
}

/// `assert_places_agree` checks that the console and the end line are silent
/// and that `changed` is 0.
#[test]
fn wp628_a_run_without_a_changed_string_says_nothing() {
    for (tag, body) in [
        // The argument keeps its spelling, and no argument is stringized.
        ("kept", "int main() { return check(detail::f(detail::S{}), STR(dint)); }\n"),
        // Nothing to move, so nothing publishes.
        ("empty", ""),
    ] {
        for options in [&[][..], LADDERS] {
            let root = test_root(&format!("wp628-none-{tag}-{}", options.len()));
            let summary = if tag == "empty" {
                run_with_standard(
                    &root,
                    "",
                    "int main() { return 0; }\n",
                    "",
                    &[],
                    options,
                    "c++20",
                )
            } else {
                run(&root, body, &[], options, "c++20")
            };
            assert_eq!(named(&summary), names(&[]), "{tag}");
        }
    }
}

/// The ordinary image, with no judge pass and with one that wins. The last
/// round's own gate is not where the second comes from.
#[test]
fn wp628_names_the_strings_of_the_gate_image_and_of_the_judged_image() {
    let source = format!("{}{TEXT}", wp438_judge::SOURCE);
    for (limit, passes) in [("0", 0), ("4", 1)] {
        let root = test_root(&format!("wp628-judge-{limit}"));
        let summary = run_with_standard(&root, limit, &source, "", &[], &[], "c++20");
        let judged: u64 =
            rounds_of(&summary).iter().filter_map(|r| get_u64(r, "m4.rq.judge.passes")).sum();
        assert_eq!(judged.min(1), passes, "{summary:?}");
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert_eq!(patch.contains("return acme::pick(t)"), passes == 1, "{patch}");
        assert_eq!(named(&summary), names(&[("text()", "m.cpp", 1)]), "{limit}");
    }
}

/// The same store again: every shard is read back, none is made.
#[test]
fn wp628_a_second_run_from_the_store_names_the_same_strings() {
    let body = format!("int main() {{ return {CALL}; }}\n");
    for options in [&[][..], LADDERS] {
        let root = test_root(&format!("wp628-again-{}", options.len()));
        let first = run(&root, &body, &[], options, "c++20");
        let expected = names(&[("main()", "m.cpp", 1)]);
        assert_eq!(named(&first), expected);
        let again = run(&root, &body, &[], options, "c++20");
        assert_eq!(get_field(&again, "strings"), get_field(&first, "strings"));
        // The store's record is the last run's, not the sum of all.
        let none =
            run(&root, "int main() { return detail::f(detail::S{}); }\n", &[], options, "c++20");
        assert_eq!(named(&none), names(&[]));
    }
}

/// A partial publication: the unit that does not parse after the move is held
/// back with its own string, and the run names the string that publishes. The
/// ordinary run rolls that unit back and, without the judge, retries with the
/// shared header left alone; with ladders the image is checked again after the withdrawal.
#[test]
fn wp628_names_the_strings_of_a_run_with_a_reader_held_back() {
    let h = "#pragma once\nnamespace legacy { template <class T> struct V { int get(); \
             int k() { return 2; } }; }\n#include \"dep/impl.h\"\n";
    let dep =
        "#pragma once\nnamespace legacy { template <class T> int V<T>::get() { return 1; } }\n";
    let unit = |own: &str| {
        format!(
            "#include \"h.h\"\n{own}int f() {{ legacy::V<int> v; return v.get() + v.k(); }}\n#include \"shared.h\"\n"
        )
    };
    let held = "namespace legacy { inline int own() { return 0; } }
#define HELD(e) held_check((e), #e)
inline int held_check(int v, const char *) { return v; }
int held() { return HELD(legacy::own()); }
";
    let source = format!("#include \"shared.h\"\n{TEXT}");
    for (mode, limit, own, options) in
        [("retry", "0", "", &[][..]), ("ordinary", "", held, &[]), ("ladders", "", held, LADDERS)]
    {
        let root = test_root(&format!("wp628-held-{mode}"));
        let summary = run_with_standard(
            &root,
            limit,
            &source,
            "",
            &[
                ("h.h", h),
                ("dep/impl.h", dep),
                ("shared.h", "namespace legacy { int shared(); }\n"),
                ("u.cpp", &unit(own)),
            ],
            options,
            "c++20",
        );
        let frozen = rows(&summary, "frozen_observers");
        assert!(
            matches!(frozen, [row] if get_str(row, "main_path").unwrap().ends_with("/u.cpp")),
            "{mode}: {summary:?}"
        );
        if mode == "retry" {
            let pins = summary.get("stayer_census").unwrap().get("pinned_by_class").unwrap();
            assert_eq!(get_u64(pins, "shared_with_held_reader"), Some(1), "{summary:?}");
        }
        assert_eq!(named(&summary), names(&[("text()", "m.cpp", 1)]), "{mode}");
    }
}

/// Several passes: the string of the first, of a later one, and of an image
/// that a replay took back.
#[test]
fn wp628_names_the_strings_of_every_pass_that_publishes() {
    let two: &[&str] = &["--site-ladders", "--passes", "2", "--assert-flatten-i4"];
    let expected = names(&[("main()", "m.cpp", 1)]);
    // The second pass gains nothing.
    let root = test_root("wp628-pass-same");
    let summary = run(&root, &format!("int main() {{ return {CALL}; }}\n"), &[], two, "c++20");
    assert_eq!(get_str(&rows(&summary, "passes")[1], "state"), Some("no_advance"));
    assert_eq!(named(&summary), expected);
    // The policy names nothing in the second survey, which is abandoned.
    let root = test_root("wp628-pass-abandoned");
    let summary = run_with_standard(
        &root,
        "3",
        "#define CHECK(e) check((e), #e)
int check(int v, const char *) { return v; }
namespace legacy { int f() { return 0; } }
int main() { return CHECK(legacy::f()); }
",
        "moves legacy::f()\n",
        &[],
        two,
        "c++20",
    );
    assert_eq!(get_str(&rows(&summary, "passes")[1], "state"), Some("abandoned"));
    assert_eq!(named(&summary), expected);
    // The gate on the combined image steps back, and its replay publishes.
    let root = test_root("wp628-pass-replay");
    let summary = run_with_standard(
        &root,
        "3",
        &format!(
            "namespace acme {{ using S=int; }}
namespace legacy {{ struct S; int other(){{return 0;}} }}
int main(){{return legacy::other();}}
{TEXT}"
        ),
        "",
        &[],
        two,
        "c++20",
    );
    let replays = rows(&summary, "replays");
    assert_eq!(get_str(&replays[0], "action"), Some("step_back"), "{summary:?}");
    assert_eq!(named(&summary), names(&[("text()", "m.cpp", 1)]));
}

/// A second pass that moves more. Its own trials start from the first pass's
/// image, where the string has already changed; the run names it against the
/// source.
#[test]
fn wp628_names_the_string_of_an_earlier_pass_after_a_later_one_gains() {
    let shared = "#define FUN ::legacy::f\nstatic int use(){return FUN(legacy::h());}\n";
    let unit = |shadow: &str| {
        format!(
            "namespace legacy {{ template<class T> int f(T*){{return 0;}} }}
namespace legacy {{ inline int* h(){{return nullptr;}} }}
namespace sub {{ namespace acme {{{shadow}}}
#include \"shared.h\"
}}
"
        )
    };
    let root = test_root("wp628-pass-gain");
    let summary = run_with_standard(
        &root,
        "5",
        &format!("{}{TEXT}", unit("")),
        "",
        &[("b.cpp", &unit(" int h(); ")), ("shared.h", shared)],
        &["--site-ladders", "--passes", "2", "--no-old-spelling-aliases"],
        "c++20",
    );
    let [first, second] = rows(&summary, "passes") else { panic!("{summary:?}") };
    for (pass, gained) in [(first, 3), (second, 1)] {
        assert_eq!(get_str(pass, "state"), Some("banked"), "{summary:?}");
        assert_eq!(get_u64(pass, "movers_gained"), Some(gained));
    }
    assert_eq!(named(&summary), names(&[("text()", "m.cpp", 1)]));
}

/// A program after [`API`] and what its run says of its strings.
struct Case<'a> {
    body: String,
    files: &'a [(&'a str, &'a str)],
    /// The standards the ladders run at. An ordinary run is at all three.
    ladders: &'a [&'a str],
    /// The published image's value; the source's is 0.
    after: i32,
    listed: &'a [(&'a str, &'a str, u64)],
}

const CASE: Case<'_> = Case {
    body: String::new(),
    files: &[],
    ladders: &STANDARDS,
    after: 5,
    listed: &[("main()", "m.cpp", 1)],
};

fn assert_case(tag: &str, case: &Case<'_>) {
    for standard in STANDARDS {
        for options in [&[][..], LADDERS] {
            if !options.is_empty() && !case.ladders.contains(&standard) {
                continue;
            }
            let root = test_root(&format!("wp628-{tag}-{standard}-{}", options.len()));
            let summary = run(&root, &case.body, case.files, options, standard);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap();
            assert!(!patch.is_empty(), "{tag} {standard}");
            let mut units = vec!["m.cpp"];
            units.extend(case.files.iter().map(|(f, _)| *f).filter(|f| f.ends_with(".cpp")));
            let result = results(&root, &units, standard);
            assert_eq!(result, (0, case.after), "{tag} {standard}");
            assert_eq!(named(&summary), names(case.listed), "{tag} {standard}");
            assert_eq!(unknown(&summary), None, "{tag} {standard}");
        }
    }
}

/// The class that only `struct Q *` declares is in no declaration list of the
/// front end, so its function is `indeterminate` (cause `undeclared_local`).
/// The value changes, and the run names the string from the front end's
/// record of the literal.
#[test]
fn wp628_a_string_beside_a_class_only_a_pointer_declares_is_named() {
    let function = |name: &str| {
        format!("int {name}() {{ struct Q *p = nullptr; return {CALL} + (p != nullptr); }}\n")
    };
    assert_case("pointer-function", &Case { body: function("main"), ..CASE });
    let header = format!("#pragma once\ninline {}", function("text"));
    let body = "#include \"q.h\"\nint main() { return text(); }\n".to_owned();
    let listed = &[("text()", "q.h", 1)];
    assert_case("pointer-header", &Case { body, files: &[("q.h", &header)], listed, ..CASE });
    let body = format!("{}int main() {{ return {CALL} + text(); }}\n", function("text"));
    let listed = &[("main()", "m.cpp", 1), ("text()", "m.cpp", 1)];
    assert_case("pointer-beside", &Case { body, after: 10, listed, ..CASE });
}

/// Three more of the same cause. Here clang lists the class nowhere either.
/// In the pair at the end `struct Q;` before the use puts the class in a
/// declaration list, and the function is determinate.
#[test]
fn wp628_a_string_beside_a_class_that_clang_lists_nowhere_is_named() {
    for (tag, body) in [
        ("cast", format!("return {CALL} + ((struct Q *)0 != 0);")),
        ("condition", format!("if (struct Q *p = nullptr) return 9; return {CALL};")),
        ("parameter", format!("void g(struct P *); return {CALL};")),
    ] {
        let body = format!("int main() {{ {body} }}\n");
        assert_case(&format!("nowhere-{tag}"), &Case { body, ladders: &["c++20"], ..CASE });
    }
    for (tag, body) in [
        ("cast", format!("struct Q; return {CALL} + ((struct Q *)0 != 0);")),
        ("variable", format!("struct Q; struct Q *p = nullptr; return {CALL} + (p != nullptr);")),
    ] {
        let body = format!("int main() {{ {body} }}\n");
        assert_case(&format!("listed-{tag}"), &Case { body, ladders: &[], ..CASE });
    }
}

/// `main()` is `unsupported` (`TypeView/VariableArray`).
#[test]
fn wp628_a_function_with_a_variable_length_array_names_its_string() {
    let body = format!("int main() {{ int n = 1; int a[n]; a[0] = 0; return {CALL} + a[0]; }}\n");
    assert_case("vla", &Case { body, ..CASE });
}

/// The row of `o::h` is `visibility_by_use`.
#[test]
fn wp628_a_function_of_a_reopened_namespace_with_visibility_names_its_string() {
    let body = format!(
        "namespace o __attribute__((visibility(\"hidden\"))) {{ int h(int); }}
namespace o {{ int h(int t) {{ return {CALL} + t; }} }}
int main() {{ return o::h(0); }}\n"
    );
    assert_case("visibility", &Case { body, listed: &[("o::h(int)", "m.cpp", 1)], ..CASE });
}

/// Each file has a `static int s()` of its own: one key, two declarations.
#[test]
fn wp628_two_static_functions_of_one_name_are_both_named() {
    let own = format!("static int s() {{ return {CALL}; }}\n");
    let other = format!("{API}{own}int a() {{ return s(); }}\n");
    let body = format!("{own}int a();\nint main() {{ return s() + a(); }}\n");
    let listed = &[("s()", "a.cpp", 1), ("s()", "m.cpp", 1)];
    assert_case("static", &Case { body, files: &[("a.cpp", &other)], after: 10, listed, ..CASE });
}

/// `first` is the main file of the first reader in plan order that noted the
/// string: here not the run's first.
#[test]
fn wp628_first_is_the_first_reader_of_the_string() {
    let header = format!("#pragma once\n{API}inline int hdr() {{ return {CALL}; }}\n");
    let reader = |name: &str| format!("#include \"h.h\"\nint {name}() {{ return hdr(); }}\n");
    // Plan order: the larger file first.
    let units = [("b.cpp", reader("b")), ("c.cpp", format!("{}// larger\n", reader("c")))];
    for options in [&[][..], LADDERS] {
        let root = test_root(&format!("wp628-first-{}", options.len()));
        let source = "int b(); int c();\nint main() { return b() + c(); }\n";
        let files = [("h.h", &*header), (units[0].0, &units[0].1), (units[1].0, &units[1].1)];
        let summary = run_with_standard(&root, "", source, "", &files, options, "c++20");
        let [row] = rows(get_field(&summary, "strings").unwrap(), "listed") else {
            panic!("{summary:?}")
        };
        assert_eq!(get_u64(row, "observers"), Some(2));
        assert!(get_str(row, "first").unwrap().ends_with("/c.cpp"), "{row:?}");
    }
}

/// The directives a header the run may not write gives, as the runner's own.
const LOOKUP: &str = "namespace legacy::detail { inline int fixed() { return 0; } }
using namespace legacy;
using namespace detail;
";

/// A separate `slip verify` of the image says the same (the helper compares
/// the two): of a string per file, of an indeterminate function's and of one
/// in the bound of a variable length array.
#[test]
fn wp628_a_separate_verify_says_the_same_of_every_kind_of_string() {
    let own = format!("static int s() {{ return {CALL}; }}\n");
    let main = format!(
        "{API}{own}int a();
int g() {{ struct Q *p = nullptr; return {CALL} + (p != nullptr); }}
int main() {{ int b[{CALL} + 1]; b[0] = 0; return s() + a() + g() + b[0]; }}\n"
    );
    let other = format!("{API}{own}int a() {{ return s(); }}\n");
    let files = [("dep/lookup.h", LOOKUP), ("m.cpp", &main), ("a.cpp", &other)];
    for (mode, options) in [("ordinary", &[][..]), ("ladders", LADDERS)] {
        let tag = format!("wp628-verify-{mode}");
        let tus = ["m.cpp", "a.cpp"];
        let (_, _, summary) = wp343_run_image(&tag, &files, &tus, true, None, options, &|_, _| ());
        let listed =
            [("g()", "m.cpp", 1), ("main()", "m.cpp", 1), ("s()", "a.cpp", 1), ("s()", "m.cpp", 1)];
        assert_eq!(named(&summary), names(&listed), "{mode}");
        assert_eq!(unknown(&summary), None, "{mode}");
    }
}

/// The first image also changes two strings of `shared.h`, which is then left
/// alone. Only the published string is named.
#[test]
fn wp628_the_strings_of_a_withdrawn_header_are_not_named() {
    let h = "#pragma once\nnamespace legacy { template <class T> struct V { int get(); \
             int k() { return 2; } }; }\n#include \"dep/impl.h\"\n";
    let dep =
        "#pragma once\nnamespace legacy { template <class T> int V<T>::get() { return 1; } }\n";
    let shared = "namespace legacy { int shared(); inline int own() { return 0; } }
#define SHARED(e) shared_check((e), #e)
inline int shared_check(int v, const char *) { return v; }
inline int first() { return SHARED(legacy::own()); }
inline int second() { return SHARED(legacy::own()); }
";
    let unit = "#include \"h.h\"
int f() { legacy::V<int> v; return v.get() + v.k(); }
#include \"shared.h\"
";
    let source = format!("#include \"shared.h\"\n{TEXT}");
    for limit in ["0", ""] {
        let root = test_root(&format!("wp628-withdrawn-{}", limit.len()));
        let files = [("h.h", h), ("dep/impl.h", dep), ("shared.h", shared), ("u.cpp", unit)];
        let summary = run_with_standard(&root, limit, &source, "", &files, &[], "c++20");
        assert_eq!(named(&summary), names(&[("text()", "m.cpp", 1)]), "{limit}");
    }
}

/// A constant expression, with the text it reads.
const CONSTANT: &str = "#define CX(e) cx((e), #e)
constexpr int cx(int v, const char *s) { return s[0] == 'd' ? v : v + 5; }
namespace legacy::detail { constexpr int k = 1; }
template <int N> struct Num { static constexpr int v = N; };
";

/// The literal is in a part of the function that no digest reads (a bound, a
/// template argument, an operand that is not evaluated), and the function's
/// row is `indeterminate`. The front end's records say which function it is,
/// and the run names its string.
#[test]
fn wp628_a_string_in_a_bound_or_an_argument_of_an_undecided_function_is_named() {
    let bound = format!("int a[{CALL} + 1]; a[0] = 0; return int(sizeof a / sizeof a[0]) - 1");
    let main = |body: &str| format!("{CONSTANT}int main() {{ {body} }}\n");
    let listed = &[("main()", "m.cpp", 1)][..];
    for (tag, body, after, listed) in [
        ("vla-bound", main(&format!("{bound} + a[0];")), 5, listed),
        (
            "bound",
            main(
                "struct Q *p = nullptr; int z[CX(detail::k)]; \
                 return int(sizeof z / sizeof z[0]) - 1 + (p != nullptr);",
            ),
            5,
            listed,
        ),
        (
            "argument",
            main("struct Q *p = nullptr; return Num<CX(detail::k)>::v - 1 + (p != nullptr);"),
            5,
            listed,
        ),
        (
            "decltype",
            main(&format!(
                "struct Q *p = nullptr; decltype({CALL}) z = 0; return z + (p != nullptr);"
            )),
            0,
            listed,
        ),
    ] {
        let files = &[("dep/lookup.h", LOOKUP)];
        assert_case(&format!("part-{tag}"), &Case { body, files, after, listed, ..CASE });
    }
}

/// The control of the array bound: here the header with the using-directives
/// has an `#if`. An ordinary run refuses the edit in the bound, so the string
/// stays and the run says nothing. The ladders publish it and name it.
#[test]
fn wp628_a_refused_edit_in_a_bound_changes_no_string() {
    let body = format!(
        "{CONSTANT}int main() {{ int a[{CALL} + 1]; a[0] = 0; \
         return int(sizeof a / sizeof a[0]) - 1 + a[0]; }}\n"
    );
    for standard in STANDARDS {
        for (options, after, listed) in
            [(&[][..], 0, &[][..]), (LADDERS, 5, &[("main()", "m.cpp", 1)])]
        {
            let root = test_root(&format!("wp628-refused-bound-{standard}-{after}"));
            let summary = run(&root, &body, &[], options, standard);
            assert_eq!(results(&root, &["m.cpp"], standard), (0, after), "{standard}");
            assert_eq!(named(&summary), names(listed), "{standard}");
            assert_eq!(unknown(&summary), None, "{standard}");
        }
    }
}

/// A type, an alignment or an exception specification computed from the text:
/// verify sees the changed declaration, and the run publishes nothing. So no
/// value changes there without a word.
#[test]
fn wp628_a_type_computed_from_the_text_is_refused() {
    const TEXT: &str = "TEXT(detail::k)";
    let types = "#define TEXT(e) ((void)(e), #e)
namespace legacy::detail { constexpr int k = 1; }
template <unsigned long N> struct A { static constexpr unsigned long v = N; };
template <unsigned long N> A<N> length(const char (&)[N]);\n";
    for (tag, declared, value) in [
        ("bound", format!("char z[sizeof({TEXT})];"), "sizeof z == 10"),
        ("argument", format!("A<sizeof({TEXT})> z;"), "z.v == 10"),
        ("character", format!("A<{TEXT}[0]> z;"), "z.v == 'd'"),
        ("alias", format!("using Z = decltype(length({TEXT}));"), "Z::v == 10"),
        ("decltype", format!("decltype(length({TEXT})) z;"), "z.v == 10"),
        ("return", format!("auto z() -> decltype(length({TEXT}));"), "decltype(z())::v == 10"),
        ("noexcept", format!("void z() noexcept(sizeof({TEXT}) == 10);"), "noexcept(z())"),
        (
            "alignas",
            format!("alignas(sizeof({TEXT}) == 10 ? 8 : 32) char z;"),
            "__alignof__(z) == 8",
        ),
    ] {
        let body = format!("{types}{declared}\nint main() {{ return ({value}) ? 0 : 5; }}\n");
        for standard in STANDARDS {
            for options in [&[][..], LADDERS] {
                let root = test_root(&format!("wp628-type-{tag}-{standard}-{}", options.len()));
                let files = &[("dep/lookup.h", LOOKUP)];
                let summary = run(&root, &body, files, options, standard);
                assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), "", "{tag}");
                assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{tag}");
                assert_eq!(results(&root, &["m.cpp"], standard), (0, 0), "{tag} {standard}");
                assert_eq!(named(&summary), names(&[]), "{tag} {standard}");
                assert_eq!(unknown(&summary), None, "{tag} {standard}");
            }
        }
    }
}

/// The literal is in an operand of `main()`, which is determinate. `g()` is
/// indeterminate and holds none, so the run says nothing of it.
#[test]
fn wp628_an_indeterminate_function_beside_the_string_is_not_counted() {
    let body = format!(
        "int g() {{ struct Q *p = nullptr; return p != nullptr; }}
int main() {{ decltype({FULL}) z = 0; return z + g(); }}\n"
    );
    assert_case("beside", &Case { body, after: 0, listed: &[], ..CASE });
}

/// [`CALL`] spelled in full: an ordinary run does not respell that one in an
/// operand that is not evaluated.
const FULL: &str = "CHECK(legacy::detail::f(legacy::detail::S{}))";

/// Known limit: no string in an operand that is not evaluated is named, and
/// no value changes.
#[test]
fn wp628_known_limit_a_string_in_an_unevaluated_operand_is_not_named() {
    for (tag, body) in [
        ("decltype", format!("int main() {{ decltype({FULL}) z = 0; return z; }}\n")),
        ("variable", format!("decltype({FULL}) z = 0;\nint main() {{ return z; }}\n")),
        ("alias", format!("using T = decltype({FULL});\nint main() {{ return T(0); }}\n")),
        (
            "return",
            format!("auto t() -> decltype({FULL}) {{ return 0; }}\nint main() {{ return t(); }}\n"),
        ),
        (
            "noexcept",
            format!(
                "void n() noexcept(noexcept({FULL})) {{}}\nint main() {{ return noexcept(n()) ? 5 : 0; }}\n"
            ),
        ),
        (
            "argument",
            format!(
                "template <unsigned long N> struct A {{ static constexpr int v = N; }};
int main() {{ return A<sizeof({FULL})>::v - 4; }}\n"
            ),
        ),
        ("bound", format!("int a[sizeof({FULL})];\nint main() {{ return int(sizeof a) - 16; }}\n")),
        (
            "local-bound",
            format!("int main() {{ int a[sizeof({FULL})]; return int(sizeof a) - 16; }}\n"),
        ),
    ] {
        assert_case(&format!("limit-{tag}"), &Case { body, after: 0, listed: &[], ..CASE });
    }
}

/// A store whose verify shards are of a version that did not record the
/// strings of an indeterminate declaration (section 71). The next run makes
/// them again: the string is named, not taken for absent or not known.
#[test]
fn wp628_a_shard_that_records_no_strings_is_made_again() {
    const STRINGS: u64 = 71;
    let sections = |store: &Path, strip: bool| {
        let mut with = 0;
        let mut dirs = vec![store.join("shards")];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(dir).unwrap().map(Result::unwrap) {
                let path = entry.path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                let bytes = fs::read(&path).unwrap();
                let shard = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
                if !shard.ids().any(|id| id == STRINGS) {
                    continue;
                }
                with += 1;
                if strip {
                    let mut old = Writer::new(Shard::KIND, Shard::VERSION);
                    for id in shard.ids().filter(|&id| id != STRINGS) {
                        old.section(id, shard.section(id).unwrap());
                    }
                    fs::write(&path, old.finish()).unwrap();
                }
            }
        }
        with
    };
    let body = format!("int main() {{ struct Q *p = nullptr; return {CALL} + (p != nullptr); }}\n");
    let expected = names(&[("main()", "m.cpp", 1)]);
    for options in [&[][..], LADDERS] {
        let root = test_root(&format!("wp628-old-shard-{}", options.len()));
        let store = root.join("store");
        assert_eq!(named(&run(&root, &body, &[], options, "c++20")), expected);
        let with = sections(&store, true);
        assert!(with > 0);
        assert_eq!(sections(&store, false), 0);
        let again = run(&root, &body, &[], options, "c++20");
        assert_eq!(named(&again), expected);
        assert_eq!(unknown(&again), None);
        assert_eq!(sections(&store, false), with);
    }
}

/// The console stops at 100 lines and says how many more. The end line, the
/// summary and the store have them all.
#[test]
fn wp628_only_the_console_is_cut_at_a_hundred_strings() {
    let mut body = String::new();
    for n in 0..101 {
        writeln!(body, "int g{n}() {{ return {CALL}; }}").unwrap();
    }
    let root = test_root("wp628-hundred");
    let summary = run(&root, &body, &[], &[], "c++20");
    assert_eq!(named(&summary).len(), 101);
}
