//! With `--site-ladders` a dependent call, resolved by argument-dependent
//! lookup where its template is instantiated, can choose another function or
//! none: the call stays, and its function or its argument's type moves. The
//! template as written compares equal. A `derived_changed` row on an
//! instantiated entity says that it changed, and the publication gate rejects
//! the image (WP-609).
//!
//! These are the wrong images of WP-620's measurement. All but one hold no
//! `using enum`; that one has a twin without it.

use super::built::{gcc, with_linker};
use super::emitted_ends::{ORDER, refused};
use super::emitted_images::{compiled_by, gccs};
use super::one_pass::by_compiler;
use super::one_pass_lists::{List, list_of, one_pass_in};
use super::unplaced_ends::released;
use super::wp438_judge::{run_configured, run_fixture, run_text, run_with_standard};
use super::wp571_split::migrate_at;
use super::wp584_compilers::{code_at, published};
use super::wp584_engine::verified_at;
use super::*;

/// `E` stays and `hit` moves: nothing finds `hit` then.
const ALONE: &str = "namespace legacy { namespace N { struct E { int v; }; \
                     inline int hit(const E&) { return 1; } } }\n";
/// `E` stays and `hit` moves: the base's `hit` is found then.
const BASE: &str = "namespace N_base { struct B {}; \
                    template <class T> int hit(const T&) { return 50; } }\n\
                    namespace legacy { namespace N { struct E : N_base::B {}; \
                    inline RESULT hit(const E&) { return 7; } } }\n";
/// The two calls of `hit` are ambiguous until one of them moves.
const AMBIGUOUS: &str = "namespace N_base { struct B {}; int hit(const B&, int); }\n\
                         namespace legacy { namespace N { struct E : N_base::B {}; \
                         inline int hit(const E&, long) { return 1; } } }\n";
/// `E` and `k` move, `g` and `h` stay: the destination's `g` is found.
const DESTINATION: &str = "#include \"dep/g.h\"\n\
                           namespace legacy { namespace N { enum class E { a = 7 };\n\
                           template <class T> constexpr int g(T, long) { return 7; }\n\
                           template <class T> int h(T, int n = g(T(), 0)) { return n; } } }\n";
const DESTINATION_G: &str = "template <class T, class = void> \
                             constexpr int g(T, int) { return 50; }";

const HIT: &str = "template <class T> concept C = requires (T t) { hit(t); };\n";
const NESTED: &str = "template <class T> struct S { int h(auto) \
                      requires (requires (T t) { hit(t); }) { return 1; } };\n\
                      template <class T> concept K = requires (S<T> s) { s.h(1); };\n";
const FAILS_FIRST: &str = "template <class T> concept C = \
                           requires (T t) { typename T::nope; } || requires (T t) { hit(t); };\n";

/// Name, what is declared outside, the program, and its value: 7, and 50 in
/// the image the ladders reach. `X` is the class `E`, `N` the program's name.
#[allow(clippy::too_many_lines)]
fn programs() -> Vec<(&'static str, String, String, &'static str)> {
    let int = || BASE.replace("RESULT", "int");
    let char = || BASE.replace("RESULT", "char");
    let alone = || ALONE.to_owned();
    let s = str::to_owned;
    vec![
        // Checks whose answer flips.
        (
            "adl_if",
            alone(),
            s("template <class T> int h(T t) \
               { if constexpr (requires { hit(t); }) return 7; else return 50; }"),
            "h(X{})",
        ),
        (
            "adl_specialization",
            alone(),
            format!(
                "{HIT}template <class T> struct S {{ static constexpr int v = 50; }};\n\
                 template <C T> struct S<T> {{ static constexpr int v = 7; }};"
            ),
            "S<X>::v",
        ),
        (
            "nested_array",
            alone(),
            format!("{NESTED}template <class T> struct V {{ char c[K<T> ? 7 : 50]; }};"),
            "sizeof(V<X>)",
        ),
        (
            "nested_if",
            alone(),
            format!(
                "{NESTED}template <class T> int g() \
                 {{ if constexpr (K<T>) return 7; else return 50; }}"
            ),
            "g<X>()",
        ),
        (
            "nested_member",
            alone(),
            format!(
                "{NESTED}template <class T> struct V \
                 {{ static constexpr int v = K<T> ? 7 : 50; }};"
            ),
            "V<X>::v",
        ),
        (
            "abbreviated_member",
            alone(),
            s("struct Z { template <class T> static int g(T t) { return h(t); }\n\
               static int h(auto t) requires (requires { hit(t); }) { return 7; }\n\
               static int h(...) { return 50; } };"),
            "Z::g(X{})",
        ),
        (
            "abbreviated_free",
            alone(),
            s("int h(auto t) requires (requires { hit(t); }) { return 7; }\n\
               int h(...) { return 50; }\ntemplate <class T> int g(T t) { return h(t); }"),
            "g(X{})",
        ),
        (
            "abbreviated_not",
            alone(),
            s("int h(auto t) requires (!requires { hit(t); }) { return 50; }\n\
               int h(...) { return 7; }\ntemplate <class T> int g(T t) { return h(t); }"),
            "g(X{})",
        ),
        (
            "defaulted_equality",
            alone(),
            s("template <class T> struct P { int v; bool operator<=>(const P&) const \
               requires (requires (T t) { hit(t); }) = default; };\n\
               template <class T> int g() \
               { if constexpr (requires (P<T> p) { p == p; }) return 7; else return 50; }"),
            "g<X>()",
        ),
        (
            "constrained_lambda",
            alone(),
            s("template <class T> int g(T t) \
               { auto l = [](auto u) requires (requires { hit(u); }) { return 7; };\n\
               if constexpr (requires { l(t); }) return 7; else return 50; }"),
            "g(X{})",
        ),
        (
            "second_array",
            alone(),
            format!("{FAILS_FIRST}template <class T> struct V {{ char c[C<T> ? 7 : 50]; }};"),
            "sizeof(V<X>)",
        ),
        (
            "second_value",
            alone(),
            format!(
                "{FAILS_FIRST}template <class T> struct V \
                 {{ static constexpr int v = C<T> ? 7 : 50; }};"
            ),
            "V<X>::v",
        ),
        (
            "second_overload",
            alone(),
            format!(
                "{FAILS_FIRST}template <class T> requires C<T> int h(T) {{ return 7; }}\n\
                 int h(...) {{ return 50; }}\ntemplate <class T> int g(T t) {{ return h(t); }}"
            ),
            "g(X{})",
        ),
        (
            "second_not",
            alone(),
            s("template <class T> concept M = !requires (T t) { hit(t); };\n\
               template <class T> concept C = M<T> || requires (T t) { typename T::nope; };\n\
               template <class T> int g() { if constexpr (C<T>) return 50; else return 7; }"),
            "g<X>()",
        ),
        (
            "ambiguous",
            s(AMBIGUOUS),
            s("template <class T> concept C = requires (T t) { hit(t, 1); };\n\
               template <class T> int g(T) { return C<T> ? 50 : 7; }"),
            "g(X{})",
        ),
        // Checks whose answer stays: the call beside them chooses the base's.
        (
            "satisfied",
            int(),
            format!("{HIT}template <C T> int h(T t) {{ return hit(t); }}"),
            "h(X{})",
        ),
        (
            "satisfied_type",
            char(),
            format!("{HIT}template <C T> int h(T t) {{ return sizeof(hit(t)) == 1 ? 7 : 50; }}"),
            "h(X{})",
        ),
        (
            "unsatisfied",
            int(),
            s("template <class T> concept C = requires (T t) { hit(t); typename T::nope; };\n\
               template <class T> int h(T t) \
               { if constexpr (C<T>) return 50; else return hit(t); }"),
            "h(X{})",
        ),
        (
            "unsatisfied_first",
            int(),
            s("template <class T> concept P1 = requires (T t) { typename T::nope; hit(t); };\n\
               template <class T> concept P2 = \
               requires (T t) { typename T::nada; } || sizeof(hit(T{})) == 4;\n\
               template <class T> int h(T t) \
               { if constexpr (!P1<T> && P2<T>) return hit(t); else return 50; }"),
            "h(X{})",
        ),
        (
            "abbreviated_value",
            int(),
            s("template <class T> concept Any = true;\n\
               template <class T> constexpr int sz(T t) { return sizeof(hit(t)); }\n\
               template <class T> struct S \
               { int h(Any auto) requires (sz(T{}) == 4) { return hit(T{}); } };"),
            "S<X>().h(1)",
        ),
        (
            "abbreviated_used",
            int(),
            s("int h(auto t) requires (requires { hit(t); }) { return hit(t); }"),
            "h(X{})",
        ),
        (
            "abbreviated_deduced",
            char(),
            s("auto h(auto t) requires (requires { hit(t); }) { return sizeof(hit(t)); }"),
            "h(X{}) == 1 ? 7 : 50",
        ),
        // The argument's type moves: the enumerator through a `using enum`,
        // and named.
        (
            "using_enum",
            s(DESTINATION),
            s("} namespace legacy { namespace N { \
               template <class T> int k() { using enum E; return h(a); } } } namespace N {"),
            "legacy::N::k<int>()",
        ),
        (
            "enumerator",
            s(DESTINATION),
            s("} namespace legacy { namespace N { \
               template <class T> int k() { return h(E::a); } } } namespace N {"),
            "legacy::N::k<int>()",
        ),
    ]
}

/// What the program prints, a line `<name> <value>` for each program.
fn printed(root: &Path, standard: &str, name: &str, vfs: bool) -> Vec<String> {
    let src = root.join("src");
    let program = root.join(name);
    let mut clang = oracle::oracle().link();
    clang.arg("-w").arg(format!("-std={standard}")).arg("-I").arg(&src);
    if vfs {
        clang.arg("-ivfsoverlay").arg(root.join("vfs.json"));
    }
    clang.arg(src.join("m.cpp"));
    for (name, ..) in programs() {
        clang.arg(src.join(format!("{name}.cpp")));
    }
    let out = clang.arg("-o").arg(&program).output().unwrap();
    assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
    let out = proc::program(program).output().unwrap();
    String::from_utf8(out.stdout).unwrap().lines().map(str::to_owned).collect()
}

/// One migration of all programs, a file each, at each standard.
#[test]
fn a_staying_call_that_finds_another_function_is_refused() {
    let programs = programs();
    let mut main = "extern \"C\" int printf(const char *, ...);\n".to_owned();
    let (mut calls, mut policy, mut destination) = (String::new(), String::new(), String::new());
    let mut files = Vec::new();
    for (name, outside, body, value) in &programs {
        let text =
            format!("{outside}namespace N {{\n{body}\nint value() {{ return {value}; }}\n}}\n")
                .replace('X', "legacy::N::E")
                .replace('N', name);
        files.push((format!("{name}.cpp"), text));
        writeln!(main, "namespace {name} {{ int value(); }}").unwrap();
        writeln!(calls, "printf(\"{name} %d\\n\", {name}::value());").unwrap();
        if outside == DESTINATION {
            writeln!(destination, "namespace acme {{ namespace {name} {{ {DESTINATION_G} }} }}")
                .unwrap();
        } else {
            writeln!(policy, "stay legacy::{name}::E").unwrap();
        }
    }
    write!(main, "int main() {{\n{calls}}}\n").unwrap();
    files.push(("dep/g.h".to_owned(), destination));
    let files: Vec<_> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let all = |value: i32| -> Vec<String> {
        programs.iter().map(|(name, ..)| format!("{name} {value}")).collect()
    };
    for standard in ["c++20", "c++23"] {
        let root = test_root(&format!("lost-calls-{standard}"));
        let options = ["--site-ladders"];
        let summary = run_with_standard(&root, "20", &main, &policy, &files, &options, standard);
        assert_eq!(printed(&root, standard, "pre", false), all(7), "{standard}");
        assert_eq!(printed(&root, standard, "post", true), all(7), "{standard}: {summary:?}");
        // Not a run that proposed nothing: the gate rejected every image, or
        // the judge pinned the function that the call lost.
        let census = summary.get("stayer_census").unwrap();
        let rows = census.get("rows").and_then(Value::as_array).unwrap();
        let text = |row: &Value, key: &str| row.get(key).unwrap().as_str().unwrap().to_owned();
        for (name, ..) in &programs {
            let stopped = rows.iter().any(|row| {
                text(row, "name").starts_with(&format!("legacy::{name}::"))
                    && ["S6:pin", "S8:verify_rejected"].contains(&text(row, "rule").as_str())
            });
            assert!(stopped, "{standard}, {name}: {rows:?}");
        }
    }
}

/// The class moves to the namespace in which a read-only header has a better
/// match for the call in the template. The image would build, and the program
/// would return 1. The one pass lists the call and proposes that `add` stays, and
/// then that `hook` does. The call finds the other function all the same while its
/// argument moves. With `T` declared, which `--back-out` kept too, `f` alone moves.
#[test]
fn a_better_match_beside_the_moved_argument_type_does_not_change_the_value() {
    let dep = "#pragma once
namespace legacy { namespace detail { inline constexpr int inner = 4; } }
namespace acme { template <class X> int hook(X, int) { return 1; } }
";
    let main = "#include \"dep/dep.h\"
namespace legacy { int f() { return 0; } }
int g();
int main() { return g(); }
";
    let other = "#include \"dep/dep.h\"
namespace legacy {
struct T { int q; };
template <class X> int add(X x) { return hook(x, 0); }
template <class X> int hook(X, long) { return 4; }
}
int g() { return legacy::add(legacy::T{0}); }
";
    let extra = [("dep/dep.h", dep), ("b.cpp", other)];
    let at_first: &[_] = &["Changed b.cpp:4", "DerivedChanged b.cpp:4", "digest_different b.cpp:4"];
    let then: &[_] = &["DerivedChanged b.cpp:4", "digest_different b.cpp:5"];
    let steps = ["", "stay legacy::add\n", "stay legacy::add\nstay legacy::hook\n"];
    for standard in ["c++20", "c++23"] {
        let tag = format!("better-match-{standard}");
        for (n, (causes, proposed)) in
            [(at_first, steps[1]), (then, "stay legacy::hook\n"), (then, "")]
                .into_iter()
                .enumerate()
        {
            let at = format!("{tag}-list-{n}");
            let list = one_pass_list(&at, standard, main, &extra, steps[n], None);
            assert_eq!(list.causes, causes, "{at}");
            list.proposes(proposed, &at);
        }
        // Builds the sources and what is published. Both return the same.
        let stays = format!("{}stay legacy::T\n", steps[2]);
        let run = migrate_at(standard, &tag, main, &extra, &stays, &ONE_PASS, None);
        assert_eq!(run.code, 4, "{standard}: {}", run.patch);
        let moved = "-namespace legacy { int f() { return 0; } }\n\
                     +namespace acme { int f() { return 0; } }\n";
        assert!(run.patch.contains(moved), "{standard}: {}", run.patch);
    }
}

const LADDERS: [&[&str]; 2] = [&["--site-ladders"], &["--judged-control"]];

/// The image is wrong: its program returns 50 instead of 7, with Clang and with
/// GCC. The class moves, and an overload in its new namespace makes the compiler
/// instantiate one of two templates earlier than before. What they do when the
/// program starts or ends then runs in the other order. No name in the sources
/// selects anything else, and verify says `verified`. The ladders compile the
/// image and refuse it (WP-713). The one pass refuses it by the digest: its item
/// has no place, and says `order` of the start and the end.
fn start_up_order(tag: &str, dep: &str, main: &str, order: &str) {
    let tag = format!("start-up-{tag}");
    for standard in ["c++20", "c++23"] {
        refused_after_a_compile(&LADDERS[..1], &tag, dep, main, standard, None, ORDER);
        let at = format!("{tag}-one-pass-{standard}");
        let list = one_pass_list(&at, standard, main, &[("dep/dep.h", dep)], "", None);
        assert_eq!(list.causes, ["digest_unknown"], "{at}");
        assert_eq!(list.said, [format!("{UNKNOWN_ORDER}; init_order: {order}")], "{at}");
    }
}

const UNKNOWN_ORDER: &str =
    "the outcome digest is unknown: image: NotCovered(order of declarations changed)";
/// The variables of the unit.
const VARIABLES: &str = "the unit starts its variables in another order, or other ones";
/// The functions with an attribute.
const FUNCTIONS: &str = "source: NotCovered(constructor or destructor function not emitted at \
                         its definition)";

/// The list with which the one pass ends, with `steps`. The database names Clang, or
/// `compiler`.
fn one_pass_list(
    at: &str,
    standard: &str,
    main: &str,
    files: &[(&str, &str)],
    steps: &str,
    compiler: Option<&oracle::Subject>,
) -> List {
    let root = test_root(at);
    let options = one_pass_in(&root, &[]);
    let options: Vec<_> = options.iter().map(String::as_str).collect();
    let ended = run_text(&root, "40", main, steps, files, (&options, standard), |db| {
        if let Some(compiler) = compiler {
            compiled_by(db, compiler.path().to_str().unwrap());
        }
    });
    list_of(&root, &ended)
}

/// The `modes` publish an image whose program returns 7 as the sources do, but
/// 50 with GCC. `strict`: `slip verify` says `verified` of the image too, and
/// not only that what is undecided refuses nothing.
fn wrong_value_with_gcc(modes: &[&[&str]], tag: &str, dep: &str, main: &str, strict: bool) {
    // Prints that GCC's half is skipped where GCC 14 is not installed.
    let gcc = gcc(&format!("a known wrong image ({tag})"));
    let extra = [("dep/dep.h", dep)];
    for standard in ["c++20", "c++23"] {
        for &mode in modes {
            let at = format!("{tag}-{standard}{}", mode.concat());
            let root = test_root(&at);
            let declared = root.join("declared.decl").into_os_string().into_string().unwrap();
            let options = [mode, &["--declared", &declared]].concat();
            let summary = run_with_standard(&root, "40", main, "", &extra, &options, standard);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}");
            if strict {
                verified_at(&root, &summary);
            }
            published_value_changes_with_gcc(&at, standard, &root, gcc.as_ref());
        }
    }
}

/// The program returns 7 as written. As published it returns 7 with Clang and
/// 50 with GCC.
fn published_value_changes_with_gcc(
    at: &str,
    standard: &str,
    root: &Path,
    gcc: Option<&oracle::Subject>,
) {
    for (file, by_gcc) in [(root.join("src/m.cpp"), 7), (published(root), 50)] {
        let value = code_at(standard, root, oracle::oracle().link(), &file);
        assert_eq!(value, Some(7), "{at}, Clang");
        if let Some(gcc) = gcc {
            let value = code_at(standard, root, with_linker(gcc), &file);
            assert_eq!(value, Some(by_gcc), "{at}, GCC");
        }
    }
}

/// The one pass publishes the image, and says that a row stayed undecided. The
/// program returns 7 as written. As published it returns 7 with Clang and 50 with
/// each GCC. The patch gives that same image. The database names Clang, or
/// `compiler`.
pub(super) fn one_pass_changes_the_value_with_gcc(
    tag: &str,
    dep: &str,
    main: &str,
    compiler: Option<&oracle::Subject>,
) {
    for standard in ["c++20", "c++23"] {
        let at = format!("{tag}-one-pass-{standard}");
        one_pass_changes_it_at(&at, standard, dep, main, compiler);
    }
}

/// The same at one standard. The result is the directory of the run.
fn one_pass_changes_it_at(
    at: &str,
    standard: &str,
    dep: &str,
    main: &str,
    compiler: Option<&oracle::Subject>,
) -> case_scratch::Scratch {
    let gccs = gccs(&format!("a limit of the one pass ({at})"));
    let root = test_root(at);
    let extra = [("dep/dep.h", dep)];
    let summary = run_fixture(&root, "40", main, "", &extra, (&ONE_PASS, standard), |db| {
        if let Some(compiler) = compiler {
            compiled_by(db, compiler.path().to_str().unwrap());
        }
    });
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}: {summary:?}");
    let said = fs::read_to_string(root.join("stdout")).unwrap();
    let undecided = "1 reader(s): 1 decided by the records, 1 of them although a row \
        stayed undecided; 0 accepted by the compiled comparison; 0 refused";
    assert!(said.lines().any(|line| line == undecided), "{at}: {said}");
    assert!(!said.contains("records overruled"), "{at}: {said}");
    let image = published(&root);
    let read = |file: &Path| fs::read_to_string(file).unwrap();
    assert_eq!(read(&patched(at, &root)), read(&image), "{at}: the patch");
    for (file, by_gcc) in [(root.join("src/m.cpp"), 7), (image, 50)] {
        let value = code_at(standard, &root, oracle::oracle().link(), &file);
        assert_eq!(value, Some(7), "{at}, Clang");
        for gcc in &gccs {
            let value = code_at(standard, &root, (gcc.build)(), &file);
            assert_eq!(value, Some(by_gcc), "{at}, {}", gcc.name);
        }
    }
    root
}

/// The same with a row that has no known place, which the run lists as released
/// (`spec/landed/migrate/WP-1104.md` §3). The database names Clang, and then GCC 14.
pub(super) fn one_pass_releases_what_gcc_changes(
    tag: &str,
    standards: &[&str],
    dep: &str,
    main: &str,
) {
    let gcc = gcc("a released row in a database of GCC");
    for standard in standards {
        for compiler in [None].into_iter().chain(gcc.as_ref().map(Some)) {
            let by = compiler.map_or("", |_| "-by-gcc");
            let at = format!("{tag}{by}-released-{standard}");
            let root = one_pass_changes_it_at(&at, standard, dep, main, compiler);
            released(&at, &root);
        }
    }
}

/// `m.cpp` of a copy of the sources with `final.patch` applied.
fn patched(at: &str, root: &Path) -> PathBuf {
    let applied = root.join("applied");
    fs::create_dir_all(applied.join("dep")).unwrap();
    for file in ["m.cpp", "dep/dep.h"] {
        fs::copy(root.join("src").join(file), applied.join(file)).unwrap();
    }
    // In a repository `git apply` skips, with success, what is outside the
    // current directory.
    let mut git = proc::tool("git");
    git.current_dir(&applied).env("GIT_CEILING_DIRECTORIES", root);
    let out = git.args(["apply", "-p0"]).arg(root.join("final.patch")).output().unwrap();
    assert!(out.status.success(), "{at}: {}", String::from_utf8_lossy(&out.stderr));
    applied.join("m.cpp")
}

/// The one pass ends with `conflicts` and publishes nothing. The result is its
/// causes ([`causes_of`]).
pub(super) fn one_pass_refuses(
    at: &str,
    standard: &str,
    main: &str,
    dep: (&str, &str),
) -> Vec<String> {
    let root = test_root(at);
    let rounds = root.join("rounds");
    let options = [&ONE_PASS[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let ended = run_text(&root, "40", main, "", &[dep], (&options, standard), |_| {});
    causes_of(&root, &ended)
}

/// The `modes` compile the image and publish nothing. The database names
/// Clang, or `compiler`.
fn refused_after_a_compile(
    modes: &[&[&str]],
    tag: &str,
    dep: &str,
    main: &str,
    standard: &str,
    compiler: Option<&oracle::Subject>,
    names: &[&str],
) {
    for &mode in modes {
        let by = compiler.map_or("", |_| "-by-gcc");
        let at = format!("{tag}{by}-{standard}{}", mode.concat());
        let root = test_root(&at);
        let extra = [("dep/dep.h", dep)];
        let summary = run_configured(&root, "40", main, "", &extra, mode, |db| {
            let mut raw = fs::read_to_string(db).unwrap().replace("c++20", standard);
            if let Some(compiler) = compiler {
                let clang = oracle::oracle().as_command_word().display().to_string();
                assert!(raw.contains(&clang), "{raw}");
                raw = raw.replace(&clang, compiler.path().to_str().unwrap());
            }
            fs::write(db, raw).unwrap();
        });
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        refused(&at, &summary, &patch, mode, names);
    }
}

/// `hit` takes a `K<long>` in the destination.
fn variable_order(tag: &str, variables: &str, [int, long]: [&str; 2]) {
    let dep = format!(
        "#pragma once
inline int n = 7;
{variables}int hit(...);
namespace acme {{ inline constexpr int hit(const K<long> &) {{ return 1; }} }}
"
    );
    let main = format!(
        "#include \"dep/dep.h\"
namespace legacy {{ struct E {{ int v; }}; }}
static_assert(requires(legacy::E e) {{ hit(e); }});
int *first = &{int};
int *second = &{long};
int main() {{ return n; }}
"
    );
    start_up_order(tag, &dep, &main, VARIABLES);
}

#[test]
fn a_static_member_that_is_instantiated_earlier_is_refused() {
    let variables = "template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 50 : 7);
template <class T> struct K { static constexpr int *p = &St<T>::v; char c[p ? 1 : 2]; };
";
    variable_order("member", variables, ["St<int>::v", "St<long>::v"]);
}

#[test]
fn a_variable_template_that_is_instantiated_earlier_is_refused() {
    let variables = "template <class T> int v = (n = sizeof(T) == 4 ? 50 : 7);
template <class T> auto touch() { return &v<T>; }
template <class T> struct K { char c[sizeof(touch<T>())]; };
";
    variable_order("template", variables, ["v<int>", "v<long>"]);
}

/// `touch` in the destination takes a `K<int>`. After the move the call finds
/// it and rejects it, and has to instantiate `K<int>` to do so. The call
/// itself selects the same function as before.
#[test]
fn a_rejected_candidate_that_instantiates_a_class_is_refused() {
    let dep = "#pragma once
inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
int touch(...);
namespace acme { int touch(const K<int> &); }
";
    let main = "#include \"dep/dep.h\"
namespace legacy { struct E { int v; }; }
static_assert(sizeof(touch(legacy::E{})) == 4);
int *b = &St<long>::v;
int *a = &St<int>::v;
int z = sizeof(K<int>);
int main() { return n; }
";
    start_up_order("rejected-candidate", dep, main, VARIABLES);
}

/// `touch` as in the test above, but `K<int>` defines the friend `flag`. The
/// image could evaluate `flag` where `pf` asks for that, and return 50. No code
/// runs at the start. Every mode published that image until the record of the
/// friends that an instantiation defines (WP-631). Now none publishes anything. The
/// one pass lists the friend and the value of `pf`.
#[test]
fn a_rejected_candidate_that_defines_a_friend_does_not_change_the_value() {
    let dep = "#pragma once
struct Tag {};
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int touch(...);
namespace acme { int touch(const K<int> &); }
inline int seven() { return 7; }
inline int fifty() { return 50; }
";
    let main = "#include \"dep/dep.h\"
namespace legacy { struct E { int v; }; }
static_assert(sizeof(touch(legacy::E{})) == 4);
int (*const pf)() = __builtin_constant_p(flag(Tag{})) ? fifty : seven;
int z = sizeof(K<int>);
int main() { return pf(); }
";
    for standard in ["c++20", "c++23"] {
        let extra = [("dep/dep.h", dep)];
        // The one pass is first, so that its own row fails if it publishes.
        let at = format!("rejected-candidate-friend-one-pass-{standard}");
        let list = one_pass_list(&at, standard, main, &extra, "", None);
        let causes = [
            "DerivedChanged m.cpp:4",
            "SideEffectUnplaced dep/dep.h:4",
            "digest_different m.cpp:4",
        ];
        assert_eq!(list.causes, causes);
        let mut said = list.said;
        said.sort_unstable();
        let friend = "SideEffectUnplaced: flag(Tag)::<injected_friend>";
        let digest = "the outcome digest is different: 1 live row(s) are not equal, first variable \
                      `pf` different";
        assert_eq!(said, ["DerivedChanged: pf::<value>", friend, digest], "{at}");

        let at = format!("rejected-candidate-friend-{standard}--site-ladders");
        let root = test_root(&at);
        let mode = ["--site-ladders"];
        let summary = run_with_standard(&root, "40", main, "", &extra, &mode, standard);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.is_empty(), "{at}: {patch}");
        assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{at}");
        assert!(format!("{summary:?}").contains("effects/injected-friend"), "{at}");
    }
}

/// After the move, the call of `hit` has to look into `K<int>`, and that
/// instantiates `template` for the type `early`.
fn attribute_order([early, template, main]: [&str; 3]) -> (String, String) {
    let dep = format!(
        "#pragma once
template <class T, class U> struct Second {{ using type = U; }};
template <class T> using Early = typename Second<T, {early}>::type;
{template}struct B {{ }};
constexpr int hit(const B &) {{ return 1; }}
namespace acme {{ constexpr int hit(const K<int> &) {{ return 1; }} }}
"
    );
    let main = format!(
        "#include \"dep/dep.h\"
namespace legacy {{ struct E : B {{ int v; }}; }}
int x = hit(legacy::E{{}}) * 0;
{main}"
    );
    (dep, main)
}

#[test]
fn a_constructor_function_that_is_instantiated_earlier_is_refused() {
    let template = "inline int n = 7;
template <class T> __attribute__((constructor)) void run() { n = sizeof(T) == 4 ? 50 : 7; }
template <class T> auto touch() { return &run<T>; }
template <class T> struct K { char c[sizeof(touch<Early<T>>())]; };
";
    let main = "void (*first)() = &run<int>;
void (*second)() = &run<long>;
int size = sizeof(K<int>);
int main() { return n; }
";
    let (dep, main) = attribute_order(["long", template, main]);
    start_up_order("constructor", &dep, &main, FUNCTIONS);
}

#[test]
fn a_destructor_function_that_is_instantiated_earlier_is_refused() {
    let template = "extern \"C\" void _exit(int);
template <class T> __attribute__((destructor)) void run() { _exit(sizeof(T) == 4 ? 7 : 50); }
template <class T> auto touch() { return &run<T>; }
template <class T> struct K { char c[sizeof(touch<Early<T>>())]; };
";
    let main = "void (*first)() = &run<long>;
void (*second)() = &run<int>;
int size = sizeof(K<int>);
int main() { return 0; }
";
    let (dep, main) = attribute_order(["int", template, main]);
    start_up_order("destructor", &dep, &main, FUNCTIONS);
}

/// KNOWN WRONG with GCC where the database names Clang, with the site ladders. Clang 19
/// leaves the objects of the section where they were. GCC 14 does not: 7 before
/// and 50 after, and the other way round with `-O2`. The comparison asks the
/// compiler of the database. If that is GCC 14 it refuses the image. The one pass
/// asks no compiler, and its digest refuses the image with each database.
#[test]
fn known_wrong_an_object_in_a_named_section_changes_its_place_with_gcc() {
    let template = "template <class T> struct St {
  __attribute__((section(\"regset\"), used)) static int v;
};
template <class T> int St<T>::v = sizeof(T) == 4 ? 7 : 50;
extern int __start_regset[];
template <class T> struct K { static constexpr int *p = &St<Early<T>>::v; char c[p ? 1 : 2]; };
";
    let main = "int *first = &St<int>::v;
int *second = &St<long>::v;
int size = sizeof(K<int>);
int main() { return __start_regset[0]; }
";
    let (dep, main) = attribute_order(["long", template, main]);
    let ladders = &LADDERS[..1];
    wrong_value_with_gcc(ladders, "start-up-section", &dep, &main, true);
    let one_pass_refuses = |by: &str, compiler| {
        for standard in ["c++20", "c++23"] {
            let at = format!("section{by}-one-pass-{standard}");
            let list = one_pass_list(&at, standard, &main, &[("dep/dep.h", &dep)], "", compiler);
            assert_eq!(list.causes, ["digest_unknown"], "{at}");
            assert_eq!(list.said, [UNKNOWN_ORDER], "{at}");
        }
    };
    one_pass_refuses("", None);
    if let Some(gcc) = gcc("the section's order in a database of GCC") {
        let names = &["regset", "_ZN2StIiE1vE", "_ZN2StIlE1vE"];
        for standard in ["c++20", "c++23"] {
            let gcc = Some(&gcc);
            refused_after_a_compile(ladders, "section", &dep, &main, standard, gcc, names);
        }
        one_pass_refuses("-by-gcc", Some(&gcc));
    }
}

/// g++ takes the `alignof` of a function type and goes on to `hit`, which has
/// another candidate after the move. Clang 19 and the front end stop before it,
/// so the record is the same in both images: it counts one place that nobody
/// looked at, and that alone refuses nothing. Only a comparison of the code g++
/// makes tells the two apart. g++ 13, 14 and 16 return 50. If the database names
/// GCC 14, both modes refuse the image (WP-713).
///
/// one pass publishes: see WP-1070. With the database of GCC 14 it does, as the next
/// test states.
#[test]
fn known_wrong_a_requirement_that_only_gcc_accepts_hides_a_later_one() {
    let _back_out = back_out::back_out();
    let (dep, main) = (ONLY_BY_GCC, USES_ONLY_BY_GCC);
    wrong_value_with_gcc(&LADDERS, "alignof-function", dep, main, false);
    if let Some(gcc) = gcc("a requirement in a database of GCC") {
        for standard in ["c++20", "c++23"] {
            let names = &["__static_init"];
            let (tag, gcc) = ("alignof-function", Some(&gcc));
            refused_after_a_compile(&LADDERS, tag, dep, main, standard, gcc, names);
        }
    }
}

/// The same program in one pass, with a database that names GCC 14. A stated limit
/// (`spec/landed/migrate/WP-1018.md` §3): the one pass asks no compiler, and judges by
/// the front end's reading.
#[test]
fn limit_other_compiler_a_requirement_that_only_gcc_accepts_is_published() {
    if let Some(gcc) = gcc("a requirement in one pass with a database of GCC") {
        let (dep, main) = (ONLY_BY_GCC, USES_ONLY_BY_GCC);
        one_pass_changes_the_value_with_gcc("alignof-function-by-gcc", dep, main, Some(&gcc));
    }
}

const ONLY_BY_GCC: &str = "#pragma once
inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
template <class T> struct Id { using type = T; };
namespace acme { int hit(const K<int> &); }
template <class T>
concept C = requires (T t) { alignof(typename Id<int(T)>::type); hit(t); };
";
const USES_ONLY_BY_GCC: &str = "#include \"dep/dep.h\"
namespace legacy { struct E { int v; }; }
bool asked = C<legacy::E>;
int *first = &St<long>::v;
int *second = &St<int>::v;
int main() { return n; }
";

/// Here `W<T>` itself asks `hit`, and g++ completes it for a pointer to its
/// member.
const TO_MEMBER: &str = "#pragma once
inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
namespace acme { int hit(const K<int> &); }
int hit(...);
template <class T> T &&dv();
template <class T> struct W { char c[sizeof(hit(dv<T>()))]; };
template <class T, class U>
concept C = requires (T t, U u) { static_cast<T &&>(t).foo(static_cast<U &&>(u)); };
";
const USES_TO_MEMBER: &str = "#include \"dep/dep.h\"
namespace legacy { struct E { int v; }; }
bool q = C<legacy::E, int W<legacy::E>::*>;
int *first = &St<long>::v;
int *second = &St<int>::v;
int main() { return n; }
";

/// The programs of the two tests below: the name, the header and the main file.
fn failed_member_calls() -> [(&'static str, String, &'static str); 4] {
    let main = "#include \"dep/dep.h\"
namespace legacy { struct E : B { int v; }; }
int asked = hit(legacy::E{});
int *first = &St<long>::v;
int *second = &St<int>::v;
int main() { return n; }
";
    let dep = |argument, asked| {
        format!(
            "#pragma once
inline int n = 7;
template <class T> struct St {{ static int v; }};
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K {{ char c[&St<T>::v ? 1 : 2]; int m; }};
struct B {{ }};
template <class T, class U>
concept C = requires (T t, U u) {{ static_cast<T &&>(t).foo({argument}); }};
constexpr int hit(const B &) {{ return 1; }}
namespace legacy {{ }}
namespace acme {{ template <class T> requires C<T, {asked}> int hit(T); }}
"
        )
    };
    [
        ("object", dep("static_cast<U &&>(u)", "K<int>"), main),
        ("reference", dep("static_cast<U &&>(u)", "K<int> &"), main),
        ("sizeof", dep("sizeof(*u)", "K<int> *"), main),
        ("pointer-to-member", TO_MEMBER.to_owned(), USES_TO_MEMBER),
    ]
}

/// `foo` is no member, and g++ goes on into the arguments of the call: it
/// completes `K<int>` there, which instantiates `St<int>::v` first. Clang 19 and
/// the front end stop at `foo`, so no row says that something changed. Of the
/// image g++ 13, 14 and 16.1 return 50, Clang 19 and 22 return 7. The site ladders
/// ask the compiler of the database, Clang here: they publish the last, for which
/// Clang's code is the same, and none of the others. So does the one pass that the
/// compiled code judges. By the digest it publishes all four (the next two tests).
#[test]
fn a_failed_member_call_that_gcc_goes_into_is_not_published() {
    let gcc = gcc("the arguments of a failed member call");
    // By the digest the one pass publishes the other three too (the next test).
    let _judge = by_compiler();
    for (name, dep, main) in failed_member_calls() {
        for standard in ["c++20", "c++23"] {
            // The comparison asks the compiler of the database, and it is Clang here.
            let equal = name == "pointer-to-member";
            let stop = if equal { "refusal_free" } else { "reader_not_accepted" };
            let at = format!("member-call-{name}-{standard}--site-ladders");
            let root = test_root(&at);
            let declared = root.join("declared.decl").into_os_string().into_string().unwrap();
            let options = ["--site-ladders", "--declared", &declared];
            let extra = [("dep/dep.h", dep.as_str())];
            let summary = run_with_standard(&root, "40", main, "", &extra, &options, standard);
            assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{at}: {summary:?}");
            if equal {
                published_value_changes_with_gcc(&at, standard, &root, gcc.as_ref());
            } else {
                let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                assert!(patch.is_empty(), "{at}: published\n{patch}");
            }
            if name != "pointer-to-member" {
                let at = format!("member-call-{name}-one-pass-{standard}");
                let list = one_pass_list(&at, standard, main, &extra, "", None);
                assert_eq!(list.causes, ["DerivedIndeterminate"], "{at}");
                // The concept, and the match of the function that asks it.
                let satisfied = "DerivedIndeterminate: bindings in the satisfaction of ";
                assert_eq!(list.said.len(), 2, "{at}: {list:?}");
                assert!(list.said.iter().all(|said| said.starts_with(satisfied)), "{at}: {list:?}");
            }
        }
    }
}

/// A stated limit of the one pass (`spec/landed/migrate/WP-1104.md` §3): 7 before and after
/// with Clang, and 50 after with GCC 13 and GCC 14, which complete the argument. The row of
/// the constraint has no known place, and the digest is equal.
#[test]
fn limit_other_compiler_wp1104_a_failed_member_call_that_gcc_goes_into_is_published() {
    let programs = failed_member_calls();
    for (name, dep, main) in programs.iter().filter(|p| p.0 != "pointer-to-member") {
        let tag = format!("member-call-{name}");
        one_pass_releases_what_gcc_changes(&tag, &["c++20", "c++23"], dep, main);
    }
}

/// A stated limit of the one pass (`spec/landed/migrate/WP-1018.md` §3): the front
/// end reads the call as Clang does, and completes no argument of it.
#[test]
fn limit_other_compiler_a_failed_member_call_with_a_pointer_to_member_is_published() {
    let tag = "member-call-pointer-to-member";
    one_pass_changes_the_value_with_gcc(tag, TO_MEMBER, USES_TO_MEMBER, None);
}

/// Names in strings the toolchain resolves (`spec/verify.md` section 8): 7
/// before, and the image would return 50. The assembler name of `wk` is the
/// mangled name of `legacy::f`. The function moves, the string stays, and the
/// linker leaves the weak symbol at zero instead of failing. Verify says
/// `verified`; the ladders compile the image and refuse it (WP-713). The one pass
/// has no digest of a string that names a symbol.
#[test]
fn a_weak_assembler_name_of_a_moved_function_is_refused() {
    let main = "#include \"dep/dep.h\"
namespace legacy { int f() { return 7; } }
extern int wk() __asm__(\"_ZN6legacy1fEv\") __attribute__((weak));
int main() { return wk ? wk() : 50; }
";
    let (tag, dep) = ("weak-assembler-name", "#pragma once\n");
    // In the source the symbol is `f` and `wk`, in the image `wk` alone.
    for standard in ["c++20", "c++23"] {
        let at = format!("{tag}-one-pass-{standard}");
        let list = one_pass_list(&at, standard, main, &[("dep/dep.h", dep)], "", None);
        assert_eq!(list.causes, ["digest_unknown m.cpp:3"], "{at}");
        assert!(list.said[0].ends_with("unknown: source: SymbolNameString"), "{at}: {list:?}");
        refused_after_a_compile(
            &LADDERS[..1],
            tag,
            dep,
            main,
            standard,
            None,
            &[
                "the symbol is one entity in the source and another in the image",
                "first at `_ZN6legacy1fEv`",
            ],
        );
    }
}
