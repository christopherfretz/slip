//! WP-474. Readers that one image cannot serve: nothing of it is published, and
//! what stands beside them is not published without them.
use super::*;

/// The read-only part of `legacy` that stays.
const DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\n\
    namespace yaml { int stays_yaml(); }\n\
    namespace sys {\nint stays_sys();\nnamespace fs { int stays_fs(); }\n}\n}\n";
const OWN_YAML: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\n\
    namespace yaml {\n#define OWN_YAML 1\nint stays_yaml();\n\n}\n}\n";
const CLEAR: &str = "#include \"own.h\"\nusing namespace legacy;\n#include \"uses.h\"\n\
    namespace legacy { int owned_fn() { return 1; } }\n\
    int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n";
// An attempt that makes a closure commits no key, so the row of
// `missing` that it cannot write is missed (WP-350). R2
// can waive it unless this reader also used a relaxed pair. Moving
// the function changes its stringized name, which gives that pair.
const DISCARDED: &str = "struct Agg { using X = Agg; };\n\
    template<class T, int N = [] { return 1; }()> auto miss(int) -> typename T::missing;\n\
    template<class T> long miss(...);\n\
    int m = sizeof(miss<Agg>(0));\n";
/// `DISCARDED` until WP-802. The row that its match missed, that of the `->`,
/// is written now: shown by builds to come between Kiln `3c6aabacdc` and
/// `7692dd3a57`, and WP-5603 there by reading.
const ARROW: &str = "template<class...> using void_t = void;\n\
    template<class T> T &&dv();\n\
    struct Agg { using X = Agg; };\n\
    template<class T, class = void> struct P { static constexpr int v = 0; };\n\
    template<class T> struct P<T, void_t<decltype(dv<T *>()->~X())>> { static constexpr int v = 1; };\n\
    static_assert(P<int>::v == 0);\n";

fn logged(name: &str) -> String {
    format!(
        "void log_call(const char *, int);\n\
        #define TRACE(expr) log_call(#expr, expr)\n\
        inline void logged() {{ TRACE(legacy::{name}()); }}\n"
    )
}

fn nominated() -> String {
    format!("{CLEAR}{DISCARDED}{}", logged("owned_fn"))
}

const SKIPPED: &str = "#ifndef OWN_FLAG\n#include \"missing.h\"\n#endif\n";

fn pending() -> String {
    format!("{CLEAR}#define OWN_FLAG 1\n#include \"dep/observe.h\"\n")
}

/// `a.cpp` needs the `yaml` of `legacy` here.
const USES: &str = "using namespace yaml;\n";
/// The second reader of `uses.h`. It has a `yaml` of its own and no `legacy`, so
/// the text that serves `a.cpp` does not parse in it, and its own text is
/// ambiguous in `a.cpp`.
const B: &str =
    "namespace yaml { int b_yaml(); }\n#include \"uses.h\"\nint user2() { return b_yaml(); }\n";
/// A mover whose out-of-line member is defined in a read-only header: `u.cpp`
/// does not parse in the image.
const H: &str = "#pragma once\nnamespace legacy { template <class T> struct V { int get(); \
    int k() { return 2; } }; }\n#include \"dep/impl.h\"\n";
const IMPL: &str =
    "#pragma once\nnamespace legacy { template <class T> int V<T>::get() { return 1; } }\n";
const U: &str = "#include \"h.h\"\nint f() { legacy::V<int> v; return v.get() + v.k(); }\n";

fn contest<'a>(reader: &'a str, more: &[(&'static str, &'a str)]) -> Vec<(&'static str, &'a str)> {
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", OWN_YAML),
        ("uses.h", USES),
        ("a.cpp", reader),
        ("dep/observe.h", SKIPPED),
        ("b.cpp", B),
    ];
    [&files, more].concat()
}

/// The readers of [`contest`], and what one image cannot give to both.
fn readers() -> [(&'static str, String, &'static str); 4] {
    let arrow = format!("{CLEAR}{ARROW}{}", logged("owned_fn"));
    [
        ("clear", CLEAR.to_owned(), "sema_no_member uses.h"),
        ("nominated", nominated(), "sema_no_member uses.h"),
        ("arrow", arrow, "sema_no_member uses.h"),
        ("pending", pending(), "sema_ambiguous_reference uses.h"),
    ]
}

#[test]
fn wp474_a_directive_that_two_readers_read_differently_is_refused() {
    for (tag, reader, cause) in readers() {
        let files = contest(&reader, &[]);
        let causes = wp343_refused(&format!("wp474-contest-{tag}"), &files, &["a.cpp", "b.cpp"]);
        assert_eq!(causes, [format!("{cause}:1")], "{tag}");
    }
}

/// The control: without the second reader the directive follows what stays.
#[test]
fn wp474_a_directive_of_one_reader_follows_what_stays() {
    for (tag, reader, _) in &readers()[..3] {
        let mut files = contest(reader, &[]);
        files.retain(|(path, _)| *path != "b.cpp");
        let (patch, _, summary) =
            wp343_run_edited(&format!("wp474-alone-{tag}"), &files, &["a.cpp"], true);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {patch}");
        assert!(patch.contains("+namespace acme { int owned_fn() { return 1; }"), "{tag}: {patch}");
        assert!(patch.contains("+using namespace ::legacy::yaml;"), "{tag}: {patch}");
    }
}

/// Links `a.cpp` in `dir` with what it calls, and returns what `user` gives with
/// clang 19 and with each of GCC 13 and 14 that the host has.
fn values(dir: &Path, standard: &str) -> Vec<Option<i32>> {
    let main = "namespace legacy { int dep_anchor() { return 2; } \
                namespace yaml { int stays_yaml() { return 4; } } }\n\
                void log_call(const char *, int) {}\nint user();\nint main() { return user(); }\n";
    fs::write(dir.join("value.cpp"), main).unwrap();
    let gcc = wp630_known_base::both_gcc();
    let compilers =
        std::iter::once(oracle::oracle().link()).chain(gcc.iter().map(oracle::Subject::command));
    let value = |mut compiler: std::process::Command| {
        compiler.env("PATH", std::env::var_os("PATH").unwrap());
        compiler.arg(format!("-std={standard}")).arg("-w");
        compiler.args([dir.join("a.cpp"), dir.join("value.cpp")]);
        let output = compiler.arg("-o").arg(dir.join("value")).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        proc::program(dir.join("value")).status().unwrap().code()
    };
    compilers.map(value).collect()
}

/// The row of the arrow is written, and the reader that has it keeps its value.
#[test]
fn wp802_a_reader_whose_arrow_has_its_row_is_published() {
    for standard in ["c++20", "c++23"] {
        let root = test_root(&format!("wp802-arrow-{standard}"));
        let reader = format!("{CLEAR}{ARROW}{}", logged("owned_fn"));
        let mut files = strict_files(&reader, (DEP, USES), Q).to_vec();
        files.retain(|(path, _)| *path != "b.cpp");
        let summary = wp438_judge::run_with_standard(
            &root,
            "",
            wp438_judge::SOURCE,
            "stay legacy::s()\n",
            &files,
            &ONE_PASS,
            standard,
        );
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        let changed: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
        assert_eq!(changed, ["a.cpp", "m.cpp", "own.h", "uses.h"]);

        let (src, patched) = (root.join("src"), root.join("patched"));
        fs::create_dir_all(patched.join("dep")).unwrap();
        for (path, text) in &files {
            fs::write(patched.join(path), text).unwrap();
        }
        let vfs = json::parse(&fs::read(root.join("vfs.json")).unwrap()).unwrap();
        for dir in wp463_ladders::rows(&vfs, "roots") {
            for file in wp463_ladders::rows(dir, "contents") {
                let blob = get_str(file, "external-contents").unwrap();
                fs::copy(blob, patched.join(get_str(file, "name").unwrap())).unwrap();
            }
        }
        let image = fs::read_to_string(patched.join("a.cpp")).unwrap();
        assert!(image.contains("TRACE(acme::owned_fn())"), "{image}");
        for dir in [&src, &patched] {
            let values = values(dir, standard);
            assert!(values.iter().all(|v| *v == Some(7)), "{standard}: {values:?}");
        }
    }
}

const Q: &str = "#include \"h.h\"\n#define CALL_S s()\nnamespace legacy {\n\
                       inline int m() { return 1; }\n}\ninline int u() { return m() + CALL_S; }\n";

fn strict_files<'a>(
    reader: &'a str,
    (dep, uses): (&'a str, &'a str),
    q: &'a str,
) -> [(&'static str, &'a str); 8] {
    [
        ("dep/keep.h", dep),
        ("own.h", OWN_YAML),
        ("uses.h", uses),
        ("a.cpp", reader),
        ("dep/observe.h", SKIPPED),
        ("b.cpp", B),
        ("h.h", "#pragma once\ninline namespace legacy {\ninline int s() { return 0; }\n}\n"),
        ("q.cpp", q),
    ]
}

/// `m.cpp` has a dependent call that only the judge certifies. It could move
/// alone, and is not published either.
#[test]
fn wp474_what_stands_beside_a_refused_reader_is_not_published() {
    let source = wp438_judge::SOURCE;
    for (tag, reader, cause) in readers() {
        let files = strict_files(&reader, (DEP, USES), Q);
        let root = test_root(&format!("wp474-beside-{tag}"));
        let causes = wp438_judge::refused_once(&root, source, "stay legacy::s()\n", &files);
        assert_eq!(causes, [format!("{cause}:1")], "{tag}");
    }
}

/// `q.cpp` reads `uses.h` with the declaration that moves skipped.
#[test]
fn wp474_a_shared_writer_of_a_refused_reader_is_not_published() {
    let plain = "#ifndef OMIT\nusing namespace yaml;\nnamespace legacy { int shared(); }\n#endif\n";
    let traced = format!(
        "#ifndef OMIT\nusing namespace yaml;\n\
        namespace legacy {{ inline int shared() {{ return 1; }} }}\n{}#endif\n",
        logged("shared")
    );
    let q = format!("{Q}#define OMIT\n#include \"uses.h\"\n");
    let spare = "namespace legacy { int spare(); }\n";
    for (tag, reader, uses, cause) in [
        ("clear", CLEAR, plain, "sema_no_member uses.h:2"),
        ("nominated", &format!("{CLEAR}{DISCARDED}"), &*traced, "sema_no_member uses.h:2"),
        ("pending", &pending(), plain, "sema_ambiguous_reference uses.h:2"),
    ] {
        let files = strict_files(reader, (DEP, uses), &q);
        let root = test_root(&format!("wp474-shared-{tag}"));
        let causes = wp438_judge::refused_once(&root, spare, "stay legacy::s()\n", &files);
        assert_eq!(causes, [cause], "{tag}");
    }
}

/// The definition of the member stays in the read-only header while its class
/// moves. `spare` and the reader of [`contest`] are not published either.
#[test]
fn wp474_a_member_defined_in_a_read_only_header_is_refused() {
    let unparsed = "parse_expected_semi_toplevel dep/impl.h:2";
    let causes = wp438_judge::refused_once(
        &test_root("wp474-member"),
        "#include \"shared.h\"\nnamespace legacy { int spare(); }\n",
        "",
        &[
            ("h.h", H),
            ("dep/impl.h", IMPL),
            ("shared.h", "namespace legacy { int shared(); }\n"),
            ("u.cpp", &format!("{U}#include \"shared.h\"\n")),
        ],
    );
    assert_eq!(causes, [unparsed]);
    for (tag, reader, cause) in &readers()[..2] {
        let files = contest(reader, &[("h.h", H), ("dep/impl.h", IMPL), ("u.cpp", U)]);
        let tus = ["a.cpp", "b.cpp", "u.cpp"];
        let causes = wp343_refused(&format!("wp474-member-{tag}"), &files, &tus);
        assert_eq!(causes, [unparsed, &format!("{cause}:1")], "{tag}");
    }
}

/// The moved `hook` would become the function that a read-only header declares.
#[test]
fn wp532_a_judged_definition_does_not_merge_with_a_read_only_declaration() {
    let source =
        format!("{}namespace legacy {{ int hook(int x){{return x;}} }}\n", wp438_judge::SOURCE);
    let dep = format!("{DEP}namespace acme {{ int hook(int); }}\n");
    for (tag, reader, cause) in &readers()[..2] {
        let files = strict_files(reader, (&dep, USES), Q);
        let root = test_root(&format!("wp532-merge-{tag}"));
        let causes = wp438_judge::refused_once(&root, &source, "stay legacy::s()\n", &files);
        assert_eq!(causes, ["ownership_merge m.cpp:19", &format!("{cause}:1")], "{tag}");
    }
}

/// The plan-wide guard of header units makes no image, not even for the reader
/// that has nothing to do with them.
#[test]
fn wp474_nine_header_units_leave_no_image() {
    let root = test_root("wp474-g1");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let guards: Vec<_> = (0..9).map(|i| format!("guard{i}.cppm")).collect();
    let mut tus = vec!["unit.cpp", "b.cpp"];
    for name in &guards {
        fs::write(src.join(name), "extern int untouched;\n").unwrap();
        tus.push(name);
    }
    fs::write(src.join("unit.cpp"), "namespace legacy {\nint a(){ return 1; }\nint s(){return 1;}\n}\nusing namespace legacy;\nint f(){return a()+s();}\n").unwrap();
    fs::write(src.join("b.cpp"), "namespace legacy { int spare(){return 9;} }\n").unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &tus);
    let db = fs::read_to_string(&cdb)
        .unwrap()
        .replace("\"-std=c++20\"", "\"-x\", \"c++\", \"-std=c++20\"");
    fs::write(&cdb, db).unwrap();
    fs::write(root.join("policy"), "stay legacy::s()\n").unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src),
        ("--policy", root.join("policy")),
        ("--store", root.join("store")),
        ("--patch", root.join("final.patch")),
        ("--summary", root.join("summary.json")),
        ("--vfs", root.join("vfs.json")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    args.extend(one_pass(&[]));
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 1, "{out}\n{err}");
    assert!(out.lines().any(|line| line == "no image: header_units"), "{out}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("pass_abandoned"));
    assert_eq!(get_str(&summary, "plan_state"), Some("incomplete"));
    assert_eq!(summary.get("overlay"), Some(&Value::Null));
    for file in ["final.patch", "vfs.json"] {
        assert!(!root.join(file).exists(), "{file}: {out}");
    }
}

/// The using-declaration can be unkeyed, so also exercise the gate limit
/// with a rejection that definitely names a live writer. The directive through
/// the alias is a trial pin. Its target still splits after the pin, so the
/// gate releases the trial when it has to withhold the reader anyway. The
/// alias alone was the rejected change here until it was accepted
/// (`alias_targets.rs`), so the directive was added.
#[test]
fn wp474_keyed_alias_obeys_the_gate_pin_limit() {
    for limit in ["0", "1"] {
        let root = test_root(&format!("wp474-alias-{limit}"));
        let summary = wp438_judge::run_with_options(
            &root,
            "0",
            "#include \"lookup.h\"\n#include \"dep/visibility.h\"\n\
             int route::f() { return 7; }\nint caller() { return route::f() - 7 + stays(); }\n",
            "stay legacy::vfs::f\nstay legacy::stays\n",
            &[
                (
                    "lookup.h",
                    "#pragma once\nnamespace legacy {\nint stays();\nnamespace vfs {\n\
                    int moving();\nint f();\n}\nnamespace route = vfs;\n\
                    namespace app { using namespace route; }\n}\n",
                ),
                ("dep/visibility.h", "using namespace legacy;\n"),
            ],
            &[ORDINARY, "--max-pins", limit],
        );
        let rounds = rounds_of(&summary);
        let first = rounds[0].get("publication").unwrap();
        assert_eq!(first.get("rejected").unwrap().as_array().unwrap().len(), 1);
        assert_eq!(get_u64(first, "frozen_added"), Some(0));
        assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
        if limit == "0" {
            assert_eq!(get_u64(first, "pins_added"), Some(0));
            assert_eq!(rounds.len(), 1);
            assert_eq!(get_str(&summary, "stop_reason"), Some("max_pins"));
            assert_eq!(summary.get("overlay"), Some(&Value::Null));
        } else {
            assert_eq!(get_u64(first, "pins_added"), Some(1));
            assert_eq!(rounds.len(), 3);
            let second = rounds[1].get("publication").unwrap();
            assert_eq!(get_u64(second, "frozen_added"), Some(1));
            assert_eq!(second.get("pins_withdrawn").unwrap().as_array().unwrap().len(), 1);
            assert_eq!(get_u64(&rounds[1], "pins_total"), Some(0));
            assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
            assert_eq!(get_str(&summary, "plan_state"), Some("partial"));
            assert!(get_str(&summary, "overlay").is_some());
        }
    }
}

#[path = "wp492_judged.rs"]
pub(super) mod wp492_judged;
#[path = "wp553_pending.rs"]
mod wp553_pending;
