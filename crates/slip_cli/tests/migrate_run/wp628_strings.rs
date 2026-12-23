//! WP-628 (`spec/migrate.md` section 8.4): a published run names every
//! changed stringized macro argument on the console, in `summary.json`, on
//! the end line and in the store.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::rows;
use super::*;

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
    let notes: Vec<_> =
        out.lines().filter(|line| line.starts_with("note: stringised argument")).collect();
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
    assert_eq!(notes, expected, "{out}");
    let end = out.lines().find(|line| line.contains(" round(s) (")).expect("end line");
    if changed == 0 {
        assert!(!end.contains("strings"), "{end}");
    } else {
        assert!(end.ends_with(&format!(", strings changed {changed}")), "{end}");
    }
}

/// `summary.json` lists what a separate `slip verify` of the image lists.
pub(super) fn assert_verify_agrees(tag: &str, summary: &Value, report: &Value) {
    let strings = get_field(summary, "strings").unwrap();
    match get_field(report, "strings") {
        Some(own) => assert_eq!(strings, own, "{tag}"),
        None => assert_eq!(get_u64(strings, "changed"), Some(0), "{tag}: {strings:?}"),
    }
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

/// The shapes for which the front end proves, in an ordinary run, that no use
/// sees the literal's array type. With ladders the image is judged, and each
/// shape publishes.
const ORDINARY: &[&str] = &["plain"];

#[test]
fn wp628_a_program_that_reads_the_text_changes_and_the_run_names_each_string() {
    let movers = "namespace legacy::detail {
struct A1 {}; struct B1 {}; struct C1 {}; struct D1 {}; struct E1 {}; struct G1 {};
int a(A1) { return 0; } int b(B1) { return 0; } int c(C1) { return 0; }
int d(D1) { return 0; } int e(E1) { return 0; } int g(G1) { return 0; }
}
";
    let every: Vec<_> = SHAPES.iter().map(|(name, _)| *name).collect();
    for standard in STANDARDS {
        for (mode, options, shapes) in
            [("ordinary", &[][..], ORDINARY), ("ladders", LADDERS, every.as_slice())]
        {
            let tag = format!("wp628-text-{mode}-{standard}");
            let root = test_root(&tag);
            let used: String = SHAPES
                .iter()
                .filter(|(name, _)| shapes.contains(name))
                .map(|(_, text)| *text)
                .collect();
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

/// Runs a program with a string that verify does not note. The run publishes
/// the change and lists only `listed` (`spec/migrate.md` section 8.4), as on
/// main. Ladders run at the standards in `ladders`. `after` is the image's
/// value, or `None` when nothing is published.
fn assert_unnamed(
    tag: &str,
    body: &str,
    files: &[(&str, &str)],
    ladders: &[&str],
    after: Option<i32>,
    listed: &[(&str, &str, u64)],
) {
    for standard in STANDARDS {
        for options in [&[][..], LADDERS] {
            if !options.is_empty() && !ladders.contains(&standard) {
                continue;
            }
            let root = test_root(&format!("wp628-{tag}-{standard}-{}", options.len()));
            let summary = run(&root, body, files, options, standard);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap();
            assert_eq!(!patch.is_empty(), after.is_some(), "{tag}: {patch}");
            let result = results(&root, &["m.cpp"], standard);
            assert_eq!(result, (0, after.unwrap_or(0)), "{tag} {standard}");
            assert_eq!(named(&summary), names(listed), "{tag} {standard}");
        }
    }
}

/// Three wrong publications: the program's value changes and nothing says so.
/// The class that only `struct Q *` declares is in no declaration list of the
/// front end, so its function is `indeterminate` (cause `undeclared_local`),
/// and verify does not note the string in it.
///
/// WP-609 is to refuse them, since the two digests of that row differ: `after`
/// is then `None` and nothing is listed. Once the class is recorded, the
/// string is named instead.
#[test]
fn wp628_known_wrong_a_class_only_a_pointer_declares_hides_the_string() {
    let function = |name: &str| {
        format!("int {name}() {{ struct Q *p = nullptr; return {CALL} + (p != nullptr); }}\n")
    };
    assert_unnamed("wrong-function", &function("main"), &[], &STANDARDS, Some(5), &[]);

    let header = format!("#pragma once\ninline {}", function("text"));
    let body = "#include \"q.h\"\nint main() { return text(); }\n";
    assert_unnamed("wrong-header", body, &[("q.h", &header)], &STANDARDS, Some(5), &[]);

    let body = format!("{}int main() {{ return {CALL} + text(); }}\n", function("text"));
    assert_unnamed("wrong-beside", &body, &[], &STANDARDS, Some(10), &[("main()", "m.cpp", 1)]);
}

/// Three more wrong publications of the same cause. Here clang lists the class
/// nowhere either.
///
/// The two digests of `main()` differ in each, so WP-609 is to refuse them:
/// `after` is then `None`. Once the class is recorded, the string is named
/// instead, as in the pair at the end: `struct Q;` before the use puts the
/// class in a declaration list.
#[test]
fn wp628_known_wrong_a_class_that_clang_lists_nowhere_hides_the_string() {
    for (tag, body) in [
        ("cast", format!("return {CALL} + ((struct Q *)0 != 0);")),
        ("condition", format!("if (struct Q *p = nullptr) return 9; return {CALL};")),
        ("parameter", format!("void g(struct P *); return {CALL};")),
    ] {
        let body = format!("int main() {{ {body} }}\n");
        assert_unnamed(&format!("wrong-{tag}"), &body, &[], &["c++20"], Some(5), &[]);
    }
    for (tag, body) in [
        ("cast", format!("struct Q; return {CALL} + ((struct Q *)0 != 0);")),
        ("variable", format!("struct Q; struct Q *p = nullptr; return {CALL} + (p != nullptr);")),
    ] {
        let body = format!("int main() {{ {body} }}\n");
        let listed = [("main()", "m.cpp", 1)];
        assert_unnamed(&format!("listed-{tag}"), &body, &[], &[], Some(5), &listed);
    }
}

/// The operand of `decltype` is not evaluated, so only the literal changes.
/// Verify answers `derived_changed` for the operands of `main()`, a definite
/// difference. WP-609 is to refuse it: `after` is then `None`.
#[test]
fn wp628_known_limit_a_string_in_a_decltype_operand_is_not_named() {
    // Spelled in full: an ordinary run does not respell [`CALL`] here.
    let call = "CHECK(legacy::detail::f(legacy::detail::S{}))";
    let body = format!("int main() {{ decltype({call}) z = 0; return z; }}\n");
    assert_unnamed("limit-decltype", &body, &[], &STANDARDS, Some(0), &[]);
}

/// The console stops at 100 lines and says how many more. The end line, the
/// summary and the store have them all.
#[test]
fn wp628_only_the_console_is_cut_at_a_hundred_strings() {
    use std::fmt::Write as _;
    let mut body = String::new();
    for n in 0..101 {
        writeln!(body, "int g{n}() {{ return {CALL}; }}").unwrap();
    }
    let root = test_root("wp628-hundred");
    let summary = run(&root, &body, &[], &[], "c++20");
    assert_eq!(named(&summary).len(), 101);
}
