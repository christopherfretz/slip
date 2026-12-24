//! A read-only `acme` has a candidate that is tried and lost, and trying it
//! needs the class `K<int>`. The move of `legacy` brings the candidate into a
//! lookup. The call is the same, no record names the candidate, and what the
//! instantiation of `K<int>` leaves behind can change a value.
//!
//! KNOWN WRONG, in all three modes: `slip migrate` publishes the programs of
//! the first two tests, and `slip verify` calls the images verified. WP-695 is
//! to treat them. Both images instantiate the same, in another order. Or the
//! candidate names `K<int>` in its return type only: the front end then
//! instantiates it where the candidate is declared, and so in both images, and
//! GCC does when the candidate is tried.
//!
//! The programs of the last two tests change a value in the same way, and are
//! not published. A friend that an instantiation defines is a finding of its
//! own (`spec/verify.md` §4 step 1b).
use super::built::{gcc, with_linker};
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::report;
use super::wp584_comparisons::verified;
use super::wp584_compilers::published;
use super::*;

/// The candidate, and a check that is false before and after the move.
const PARAMETER: &str = "int touch(...);
namespace acme { int touch(const K<int> &); }
template <class...> using vt = void;
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct X<T, vt<decltype(touch(T()))>> { static constexpr int v = 9; };
";
/// The same with a check that is a call.
const CALL: &str = "int touch(...);
namespace acme { int touch(const K<int> &); }
template <class T, class = decltype(touch(T()))> constexpr int pick(T *) { return 9; }
template <class T> constexpr int pick(...) { return 7; }
template <class T> struct X { static constexpr int v = pick<T>((T *)0); };
";
/// The move, and the use of the check.
const MOVE: &str = "namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
";
/// `K<int>` defines `flag`, which is declared before.
const FLAG: &str = "struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
";
/// `K<int>` makes `St<int>` start or emit something.
const HOLDS: &str = "template <class T> struct K { char c[&St<T>::WHAT ? 1 : 2]; };\n";
/// `St<T>::f` runs at start-up.
const CONSTRUCTOR: &str = "inline int n = 7;
template <class T> struct St { [[gnu::used, gnu::constructor]] static void f() { n = 50; } };\n";
/// `St<long>`, and then `St<int>` if nothing asked for it before.
const LONG_FIRST: &str = "auto *b = &St<long>::WHAT;\nint z = sizeof(K<int>);\n";

/// What the dependency has before the candidate, and what observes it.
pub(super) struct Program {
    pub name: &'static str,
    pub dep: String,
    pub main: String,
    /// GCC 13 gives the values of GCC 14, and Clang 22 those of the Clang of
    /// the tests. Each is asked if there is one.
    pub older: bool,
}

fn program(name: &'static str, dep: &str, candidate: &str, main: &str) -> Program {
    let dep = format!("#pragma once\n{dep}{candidate}");
    Program { name, dep, main: format!("#include \"dep/dep.h\"\n{MOVE}{main}"), older: false }
}

fn holds(dep: &str, what: &str) -> String {
    format!("{dep}{}", HOLDS.replace("WHAT", what))
}

const MODES: [(&str, &[&str]); 3] =
    [("engine", &["--judged-control"]), ("ladders", &["--site-ladders"]), ("ordinary", &[])];

/// A compiler rejects the program.
pub(super) const REJECTED: i32 = -1;

/// The value of `main` with Clang, with GCC 14 if there is one, and if
/// `older` with the GCC 13 and the Clang 22 that there are. With each value:
/// whether it is GCC's.
fn values(root: &Path, standard: &str, main: &Path, older: bool) -> Vec<(bool, i32)> {
    let mut compilers = vec![(false, oracle::oracle().link())];
    compilers
        .extend(gcc("the programs with a lost candidate").map(|gcc| (true, with_linker(&gcc))));
    if older {
        for (is_gcc, name) in [(true, "g++-13"), (false, "clang++-22")] {
            compilers.extend(oracle::find_subject(&[name]).map(|c| (is_gcc, with_linker(&c))));
        }
    }
    let value = |mut compiler: std::process::Command| {
        compiler.arg(format!("-std={standard}")).arg("-w").arg("-I").arg(root.join("src"));
        let out = compiler.arg(main).arg("-o").arg(root.join("prog")).output().unwrap();
        if !out.status.success() {
            eprintln!("{}", String::from_utf8_lossy(&out.stderr));
            return REJECTED;
        }
        proc::program(root.join("prog")).status().unwrap().code().unwrap()
    };
    compilers.into_iter().map(|(is_gcc, compiler)| (is_gcc, value(compiler))).collect()
}

/// The values of a program before and after the move.
pub(super) type Values = [i32; 2];

/// Migrates each program in each mode, and compares its values with Clang and
/// with GCC. All are published, and these are the images.
pub(super) fn published_values(set: &str, programs: &[(Program, Values, Values)]) -> Vec<String> {
    published_values_at(&["c++17", "c++20", "c++23"], set, programs)
}

pub(super) fn published_values_at(
    standards: &[&str],
    set: &str,
    programs: &[(Program, Values, Values)],
) -> Vec<String> {
    let mut images = Vec::new();
    for &standard in standards {
        for (p, clang, gcc) in programs {
            for (mode, options) in MODES {
                let at = format!("{set}-{}-{mode}-{standard}", p.name);
                let root = test_root(&at);
                let path = root.join("declared.decl");
                let mut options = options.to_vec();
                options.extend(["--declared", path.to_str().unwrap()]);
                let dep = [("dep/dep.h", p.dep.as_str())];
                let summary = run_with_standard(&root, "40", &p.main, "", &dep, &options, standard);
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}");
                if mode == "engine" {
                    let control = report(&summary).get("judged_control").unwrap();
                    assert_eq!(get_str(control, "stop"), Some("published"), "{at}: {control:?}");
                }
                let image = published(&root);
                images.push(fs::read_to_string(&image).unwrap());
                if mode == "engine" {
                    verified(&at, &root, &path, &image);
                }
                let before = values(&root, standard, &root.join("src/m.cpp"), p.older);
                let after = values(&root, standard, &image, p.older);
                for ((is_gcc, before), (_, after)) in before.into_iter().zip(after) {
                    let expected = if is_gcc { gcc } else { clang };
                    assert_eq!([before, after], *expected, "{at}, GCC: {is_gcc}");
                }
            }
        }
    }
    images
}

/// KNOWN WRONG, WP-695: `St<int>` comes before `St<long>` after the move.
#[test]
fn known_wrong_another_order_of_instantiation_is_published() {
    let section = "template <class T> struct St { static const int v; };
template <class T> [[gnu::used, gnu::section(\"tab\")]] const int St<T>::v = \
sizeof(T) == 4 ? 50 : 7;\n";
    let start = "inline int n = 7;
template <class T> struct St { [[gnu::used, gnu::constructor]] static void f() \
{ n = sizeof(T) == 4 ? 7 : 50; } };\n";
    let last = |what: &str, main: &str| LONG_FIRST.replace("WHAT", what) + main;
    published_values(
        "lost-candidate",
        &[
            (
                program(
                    "address",
                    &holds(
                        "template <class T> struct St { [[gnu::used]] static inline int v = sizeof(T); };\n",
                        "v",
                    ),
                    CALL,
                    &last(
                        "v",
                        "int main() { return (char *)&St<int>::v > (char *)&St<long>::v ? 7 : 50; }\n",
                    ),
                ),
                [7, 7],
                [7, 50],
            ),
            (
                program(
                    "section",
                    &holds(section, "v"),
                    PARAMETER,
                    &last(
                        "v",
                        "extern \"C\" const int __start_tab[];\nint main() { return __start_tab[0]; }\n",
                    ),
                ),
                [7, 50],
                [7, 50],
            ),
            (
                program(
                    "constructor",
                    &holds(start, "f"),
                    PARAMETER,
                    &last("f", "int main() { return n; }\n"),
                ),
                [7, 50],
                [50, 50],
            ),
        ],
    );
}

/// The candidate names `K<int>` in its return type only.
fn return_type() -> String {
    CALL.replace(
        "int touch(const K<int> &);",
        "template <class U> auto touch(U) -> decltype(K<int>(), typename U::nope());",
    )
}

/// KNOWN WRONG, WP-695: GCC instantiates `K<int>` after the move only.
#[test]
fn known_wrong_an_instantiation_of_the_other_compiler_is_published() {
    let dep = holds(CONSTRUCTOR, "f");
    let program = program("return-type", &dep, &return_type(), "int main() { return n; }\n");
    let program = Program { older: true, ..program };
    published_values("lost-candidate", &[(program, [50, 50], [7, 50])]);
}

/// Nothing is published, and these are the values that the image would have.
fn refused(
    standards: &[&str],
    modes: &[(&str, &[&str])],
    programs: &[(Program, &str, Values, Values)],
) {
    for standard in standards {
        for (p, not_engine, clang, gcc) in programs {
            for (mode, options) in modes {
                let at = format!("lost-candidate-{}-{mode}-{standard}", p.name);
                let root = test_root(&at);
                let dep = [("dep/dep.h", p.dep.as_str())];
                let summary = run_with_standard(&root, "40", &p.main, "", &dep, options, standard);
                let stop = if *mode == "engine" { "rejected" } else { not_engine };
                assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{at}");
                let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                assert!(patch.is_empty(), "{at}: {patch}");
                let before = values(&root, standard, &root.join("src/m.cpp"), p.older);
                let moved = root.join("moved.cpp");
                fs::write(&moved, p.main.replace("legacy", "acme")).unwrap();
                let after = values(&root, standard, &moved, p.older);
                for ((is_gcc, before), (_, after)) in before.into_iter().zip(after) {
                    let expected = if is_gcc { gcc } else { clang };
                    assert_eq!([before, after], *expected, "{at}, GCC: {is_gcc}");
                }
            }
        }
    }
}

/// `K<int>` defines a friend that both images declare and use.
#[test]
fn a_friend_that_the_lost_candidate_defines_is_refused() {
    let weak = "extern \"C\" [[gnu::weak]] int probe();
template <class T> struct K { friend int probe() { return 1; } };\n";
    let run = "template <class T> int run() { return __builtin_constant_p(flag(T{})) ? 50 : 7; }\n";
    let stop = "base_verified";
    let programs = [
        (
            program(
                "weak",
                weak,
                PARAMETER,
                "int main() { int (*volatile p)() = probe; return p ? 50 : 7; }\n",
            ),
            stop,
            [7, 50],
            [7, 50],
        ),
        (
            program(
                "template",
                &format!("{FLAG}{run}"),
                PARAMETER,
                "int main() { return run<Tag>(); }\n",
            ),
            stop,
            [7, 50],
            [7, 50],
        ),
        (
            program(
                "inline-function",
                FLAG,
                PARAMETER,
                "inline int run() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }
int main() { return run(); }\n",
            ),
            stop,
            [7, 50],
            [7, 7],
        ),
        (
            Program {
                older: true,
                ..program(
                    "return-type-friend",
                    FLAG,
                    &return_type(),
                    "constexpr int y = __builtin_constant_p(flag(Tag{})) ? 50 : 7;
int main() { return y; }\n",
                )
            },
            stop,
            [50, 50],
            [7, 50],
        ),
    ];
    refused(&["c++17", "c++20", "c++23"], &MODES, &programs);
}

/// The same candidate, where something that is compared differs as well. The
/// image would give 50 instead of 7, and is not published.
#[test]
fn a_lost_candidate_that_shows_is_refused() {
    let detect = "template <class T, int = flag(T{})> constexpr int det(int) { return 50; }
template <class T> constexpr int det(long) { return 7; }\n";
    let deduced = "struct Tag { };
auto flag(Tag);
template <class T> struct K { friend auto flag(Tag) { return 1; } };
template <class T, class = decltype(flag(T{}))> constexpr int det(int) { return 50; }
template <class T> constexpr int det(long) { return 7; }\n";
    let start = "inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = 50);\n";
    let order = "inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);\n";
    let used = "extern \"C\" [[gnu::weak, gnu::used]] int probe();
template <class T> struct K { friend int probe() { return 1; } };\n";
    let constant = "int main() { return y; }\n";
    let number = "int main() { return n; }\n";
    let program = |name, dep: &str, main: &str| program(name, dep, PARAMETER, main);
    // The reason of the ladders. The engine rejects each image.
    let (reader, base) = ("reader_not_accepted", "base_verified");
    let programs = [
        (
            program(
                "constant",
                FLAG,
                &format!(
                    "constexpr int y = __builtin_constant_p(flag(Tag{{}})) ? 50 : 7;\n{constant}"
                ),
            ),
            base,
        ),
        (
            program(
                "default-argument",
                &format!("{FLAG}{detect}"),
                &format!("constexpr int y = det<Tag>(0);\n{constant}"),
            ),
            base,
        ),
        (
            program(
                "deduced-type",
                deduced,
                &format!("constexpr int y = det<Tag>(0);\n{constant}"),
            ),
            base,
        ),
        (
            program(
                "array",
                FLAG,
                &format!(
                    "int y = sizeof(int[__builtin_constant_p(flag(Tag{{}})) ? 50 : 7]) / 4;\n{constant}"
                ),
            ),
            base,
        ),
        (
            program(
                "weak-used",
                used,
                "int main() { int (*volatile p)() = probe; return p ? 50 : 7; }\n",
            ),
            base,
        ),
        (program("start", &holds(start, "v"), number), reader),
        (program("constructor-alone", &holds(CONSTRUCTOR, "f"), number), reader),
        (
            program("start-order", &holds(order, "v"), &(LONG_FIRST.replace("WHAT", "v") + number)),
            reader,
        ),
    ];
    let programs = programs.map(|(program, ladders)| (program, ladders, [7, 50], [7, 50]));
    refused(&["c++20", "c++23"], &MODES[..2], &programs);
}
