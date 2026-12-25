//! WP-584. STATED LIMITS, not wanted behaviour: where two compilers give
//! one program two meanings, Slip judges by the front end's reading.
//!
//! In the first three tests a braced list meets two overloads, and the
//! parameter class of one has only an explicit constructor for it. By
//! [over.match.list]/1 and CWG 2856 both count, so the call is ambiguous. GCC 14
//! does that. Clang 19, and with it the front end, drops the explicit one and
//! selects the other.
//!
//! The ladders and the engine do not publish the third one, and not because of
//! the overload either: verify cannot decide the lambda. Without a lambda every
//! mode publishes the image (`explicit_constraint` and `explicit_deduction` of
//! `common/failed_lookup.rs`).
//!
//! In the first two the lambda has a directive and stands in an array bound, and
//! the directive is redirected to a namespace that a dependency opens too.
//!
//! No mode publishes the first one, and not because of the overload: the
//! instantiation of the generic lambda writes the directive's namespace in its
//! place, with no alternate (`spec/digest-kinds.md` §11.12). So the twin on
//! which the compilers agree is lost with it. With the engine `f` then stays
//! (WP-636), and nothing is left to publish. Verify still cannot decide the
//! lambda in the array bound, but no edit reaches it (WP-623).
//!
//! The ordinary mode publishes the second one since WP-785.
use super::built::{gcc, with_linker};
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::{report, rows};
use super::wp636_stays::{causes, first_rejection};
use super::*;
use std::process::Command;

/// Each mode ends in the same way at every standard that has the program.
const STANDARD: &str = "c++23";

/// The members of `X`, the members of `Y`, and the list that is passed.
const LISTS: [(&str, &str, &str); 2] =
    [("explicit constexpr X() {}", "", "{}"), ("explicit constexpr X(int) {}", "int a;", "{1}")];

/// A constraint.
const REQUIRES: &str = "#include \"dep/dep.h\"
namespace legacy { inline int f() { return 0; } }
constexpr int k(Y, int) { return 7; }
int g() {
  char a[([](auto x) {
    using namespace legacy;
    if constexpr (requires { k(LIST, x); }) return 7; else return 50;
  }(0))];
  return sizeof a;
}
int main() { return g() + legacy::f(); }
";
/// The same question as a deduction failure. C++17 can say it too.
const DECLTYPE: &str = "#include \"dep/dep.h\"
namespace legacy { inline int f() { return 0; } }
constexpr int k(Y, int) { return 7; }
template <class T> T &&dv();
template <class F, class = decltype(dv<F>()(0))> constexpr int can(int) { return 7; }
template <class F> constexpr int can(long) { return 50; }
int g() {
  constexpr int n = 0;
  char a[([] {
    using namespace legacy;
    auto t = [](auto x) -> decltype(k(LIST, x), char()) { return 0; };
    return can<decltype(t)>(0);
  }())];
  return sizeof a + n;
}
int main() { return g() + legacy::f(); }
";

/// Builds `main` with one compiler and gives the exit code of the program.
fn code(root: &Path, compiler: Command, main: &Path) -> Option<i32> {
    code_at(STANDARD, root, compiler, main)
}

pub(super) fn code_at(
    standard: &str,
    root: &Path,
    mut compiler: Command,
    main: &Path,
) -> Option<i32> {
    compiler.arg(format!("-std={standard}")).arg("-w").arg("-I").arg(root.join("src"));
    let out = compiler.arg(main).arg("-o").arg(root.join("prog")).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    proc::program(root.join("prog")).status().unwrap().code()
}

/// The read-only `acme` has a function that is named `k` or not. With `k`
/// the image is WRONG with GCC, 50 and not 7, and right with Clang. Without it
/// both give 7. In neither case is anything published.
fn limit(tag: &str, main: &str) {
    let gcc = gcc("the two-compiler limit");
    for (i, (x, y, list)) in LISTS.iter().enumerate() {
        let main = &main.replace("LIST", list);
        let dep = |name: &str| {
            format!(
                "struct X {{ {x} }};\nstruct Y {{ {y} }};\n\
                 namespace acme {{ constexpr int {name}(X, int) {{ return 9; }} }}\n"
            )
        };
        disagree(&format!("{tag}-{i}-k"), main, &dep("k"), gcc.as_ref(), 50);
        disagree(&format!("{tag}-{i}-other"), main, &dep("other"), gcc.as_ref(), 7);
    }
}

fn movers(summary: &Value) -> Option<u64> {
    get_u64(get_field(summary, "stayer_census").unwrap(), "movers")
}

/// The published `m.cpp`, the only file that these runs change.
pub(super) fn published(root: &Path) -> PathBuf {
    let image = root.join("image.cpp");
    let vfs = fs::read_to_string(root.join("vfs.json")).unwrap();
    let vfs = vfs.split("\"external-contents\": \"").nth(1).unwrap();
    fs::copy(vfs.split('"').next().unwrap(), &image).unwrap();
    image
}

fn disagree(tag: &str, main: &str, dep: &str, gcc: Option<&oracle::Subject>, by_gcc: i32) {
    // The engine is first, so that its own row fails if it publishes.
    for mode in [&["--judged-control"][..], &["--site-ladders"], &[]] {
        let at = format!("wp584-compilers-{tag}{}", mode.concat());
        let root = test_root(&at);
        let extra = [("dep/dep.h", dep)];
        let summary = run_with_standard(&root, "40", main, "", &extra, mode, STANDARD);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        assert!(patch.is_empty(), "{at}: {patch}");
        let stop = get_str(&summary, "stop_reason").unwrap();
        if mode == ["--judged-control"] {
            assert_eq!(stop, "base_verified", "{at}");
            assert_eq!(movers(&summary), Some(0), "{at}");
            let control = report(&summary).get("judged_control").unwrap();
            let [reader] = rows(control, "overruled") else { panic!("{at}: {control:?}") };
            let rows = rows(reader, "rows");
            assert!(!rows.is_empty(), "{at}");
            // The generic lambda with the constraint is not recorded completely,
            // and its recorded part differs.
            let first = first_rejection(&summary);
            let changed = |row: &String| row.starts_with("m.cpp: finding: Changed");
            let open = |row: &String| row.starts_with("m.cpp: finding: DerivedIndeterminate");
            assert!(first.iter().any(changed), "{at}: {first:?}");
            assert!(first.iter().all(|row| changed(row) || open(row)), "{at}: {first:?}");
            // `f` stays for the finding, and the lambda is still undecided (WP-636).
            assert_eq!(causes(&root, &summary), ["finding: Changed: all of m.cpp: legacy::f()"]);
            let kind = |r| get_str(r, "kind") == Some("DerivedIndeterminate");
            assert!(rows.iter().all(kind), "{rows:?}");
        } else {
            let ladders = !mode.is_empty();
            assert_eq!(stop, if ladders { "base_verified" } else { "verify_rejected" }, "{at}");
            let [frozen] = rows(&summary, "frozen_observers") else { panic!("{at}: {summary:?}") };
            assert_eq!(get_str(frozen, "cause"), Some("verify_rejected"), "{at}");
        }
        if !mode.is_empty() {
            continue;
        }
        // The program, and the image that the ordinary run published before WP-602.
        let moved = root.join("moved.cpp");
        fs::write(&moved, main.replace("legacy", "acme")).unwrap();
        for (text, by_gcc) in [(root.join("src/m.cpp"), 7), (moved, by_gcc)] {
            assert_eq!(code(&root, oracle::oracle().link(), &text), Some(7), "{at}");
            if let Some(gcc) = gcc {
                assert_eq!(code(&root, with_linker(gcc), &text), Some(by_gcc), "{at}");
            }
        }
    }
}

#[test]
fn wp584_limit_two_compilers_that_disagree_on_a_constraint() {
    limit("requires", REQUIRES);
}

#[test]
fn wp584_known_wrong_two_compilers_that_disagree_on_a_deduction() {
    let gcc = gcc("the two-compiler limit on a deduction");
    for (i, (x, y, list)) in LISTS.iter().enumerate() {
        let main = &DECLTYPE.replace("LIST", list);
        let standards: &[&str] = if i == 0 { &["c++17", "c++20", "c++23"] } else { &["c++23"] };
        for (name, by_gcc) in [("k", 50), ("other", 7)] {
            let dep = format!(
                "struct X {{ {x} }};\nstruct Y {{ {y} }};\n\
                 namespace acme {{ constexpr int {name}(X, int) {{ return 9; }} }}\n"
            );
            for standard in standards {
                let at = format!("wp584-compilers-decltype-{i}-{name}-{standard}");
                undecided(&at, main, &dep, gcc.as_ref(), by_gcc, standard);
            }
        }
    }
}

/// KNOWN WRONG with `by_gcc` 50: the ordinary run publishes an image that gives
/// 50 with GCC 14, and 7 with Clang. Verify has the same rows for the twin that
/// is right with both, so no row tells them apart. The database names Clang
/// here, and for that build the image is right.
///
/// The engine and the ladders refuse both, for verify cannot decide the lambda.
/// These rows turn with WP-713, which asks the database's compiler: with Clang
/// both images are then published, and with GCC only the right twin.
fn undecided(
    at: &str,
    main: &str,
    dep: &str,
    gcc: Option<&oracle::Subject>,
    by_gcc: i32,
    standard: &str,
) {
    // The engine is first, so that its own row fails if it publishes.
    for mode in [&["--judged-control"][..], &["--site-ladders"], &[]] {
        let root = test_root(&format!("{at}{}", mode.concat()));
        let at = format!("{at} {mode:?}");
        let extra = [("dep/dep.h", dep)];
        let summary = run_with_standard(&root, "40", main, "", &extra, mode, standard);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        let stop = get_str(&summary, "stop_reason").unwrap();
        if mode == ["--judged-control"] {
            assert_eq!((stop, &*patch, movers(&summary)), ("base_verified", "", Some(0)), "{at}");
            let first = first_rejection(&summary);
            let open = |row: &String| row.starts_with("m.cpp: finding: DerivedIndeterminate");
            assert!(!first.is_empty() && first.iter().all(open), "{at}: {first:?}");
        } else if !mode.is_empty() {
            assert_eq!((stop, &*patch), ("reader_not_accepted", ""), "{at}");
            let [reader] = rows(get_field(&summary, "not_accepted").unwrap(), "readers") else {
                panic!("{at}: {summary:?}")
            };
            let reason = get_field(reader, "reason").unwrap();
            assert_eq!(get_str(reason, "kind"), Some("derived_indeterminate"), "{at}");
        } else {
            assert_eq!((stop, movers(&summary)), ("refusal_free", Some(1)), "{at}");
            for (text, by_gcc) in [(root.join("src/m.cpp"), 7), (published(&root), by_gcc)] {
                let clang = oracle::oracle().link();
                assert_eq!(code_at(standard, &root, clang, &text), Some(7), "{at}");
                if let Some(gcc) = gcc {
                    let gcc = with_linker(gcc);
                    assert_eq!(code_at(standard, &root, gcc, &text), Some(by_gcc), "{at}");
                }
            }
        }
    }
}

/// The function stands in the moving namespace, so no directive is redirected.
const INSIDE: &str = "#include \"dep/dep.h\"
namespace legacy { constexpr int k(Y, int) { return 7; }
int g() {
  char a[([](auto x) {
    if constexpr (requires { k({}, x); }) return 7; else return 50;
  }(0))];
  return sizeof a;
} }
int main() { return legacy::g(); }
";

/// The limit where a mode still publishes: the ordinary run, whose image gives
/// 50 with GCC. That is the old loop's, and no package owns it.
///
/// With `k` the image is WRONG with GCC, 50 and not 7, and right with Clang.
/// Its twin is right with both. The engine and the ladders publish neither, for
/// the same rows: verify cannot decide the lambda in the array bound. So
/// their refusal does not show that they see the fault. If a change lets the
/// twin through, look here at what happens to the program.
#[test]
fn wp584_limit_two_compilers_that_disagree_in_the_moving_namespace() {
    let gcc = gcc("the two-compiler limit in the moving namespace");
    for (name, by_gcc) in [("k", 50), ("other", 7)] {
        let dep = format!(
            "struct X {{ explicit constexpr X() {{}} }};\nstruct Y {{ }};\n\
             namespace acme {{ constexpr int {name}(X, int) {{ return 9; }} }}\n"
        );
        for standard in ["c++20", "c++23"] {
            let at = format!("wp584-compilers-inside-{name}-{standard}");
            let run = |mode: &[&str]| {
                let root = test_root(&format!("{at}{}", mode.concat()));
                let extra = [("dep/dep.h", dep.as_str())];
                let summary = run_with_standard(&root, "40", INSIDE, "", &extra, mode, standard);
                let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                (root, summary, patch)
            };
            // The first image is refused, and then all that `m.cpp` reads stays.
            let (_, summary, patch) = run(&["--judged-control"]);
            let stop = (get_str(&summary, "stop_reason"), &*patch);
            assert_eq!(stop, (Some("base_verified"), ""), "{at}");
            assert_eq!(movers(&summary), Some(0), "{at}");
            let control = report(&summary).get("judged_control").unwrap();
            let [stay] = rows(control, "stays") else { panic!("{at}: {control:?}") };
            let [reader] = rows(stay.get("unpublished").unwrap(), "readers") else {
                panic!("{at}: {stay:?}")
            };
            let mut found: Vec<_> = rows(reader, "rows")
                .iter()
                .map(|row| {
                    let evidence = get_field(row, "evidence").unwrap();
                    let place = |side| {
                        let place = get_field(evidence, side).unwrap();
                        ["node", "what"].map(|k| get_str(place, k).unwrap())
                    };
                    assert_eq!(get_str(row, "reason"), Some("unverified"), "{at}");
                    assert_eq!(get_str(evidence, "kind"), Some("DerivedIndeterminate"), "{at}");
                    assert_eq!(place("pre"), place("post"), "{at}");
                    place("post")
                })
                .collect();
            found.sort_unstable();
            let undecided = ["function", "operands", "resolved"];
            assert_eq!(found, undecided.map(|part| [part, "undeclared_local"]), "{at}");

            let (_, summary, patch) = run(&["--site-ladders"]);
            let stop = (get_str(&summary, "stop_reason"), &*patch);
            assert_eq!(stop, (Some("reader_not_accepted"), ""), "{at}");
            let [reader] = rows(get_field(&summary, "not_accepted").unwrap(), "readers") else {
                panic!("{at}: {summary:?}")
            };
            let reason = get_field(reader, "reason").unwrap();
            let reason = (get_str(reason, "kind"), get_u64(reason, "n"));
            assert_eq!(reason, (Some("derived_indeterminate"), Some(3)), "{at}");

            let (root, summary, _) = run(&[]);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}");
            for (text, by_gcc) in [(root.join("src/m.cpp"), 7), (published(&root), by_gcc)] {
                let clang = oracle::oracle().link();
                assert_eq!(code_at(standard, &root, clang, &text), Some(7), "{at}");
                if let Some(gcc) = &gcc {
                    let gcc = with_linker(gcc);
                    assert_eq!(code_at(standard, &root, gcc, &text), Some(by_gcc), "{at}");
                }
            }
        }
    }
}

/// WP-622: the image is published, and with GCC the program then gives
/// another value. The declaration of `hv` moves and its definition stays.
/// With C linkage they are still one function, but GCC finds no body for it
/// in a constant expression and drops the overload.
#[test]
fn wp584_limit_a_split_constexpr_c_function_gives_another_value_with_gcc() {
    let main = "#define OPEN namespace legacy
namespace legacy {
struct N { int n; };
template <class T> constexpr int hv(T) { return 9; }
template <class T> constexpr int look(T t) { return hv(t); }
}
#define BOTH(M) OPEN { extern \"C\" constexpr int hv(N); } \\
  namespace M { extern \"C\" constexpr int hv(N a) { return a.n; } }
BOTH(legacy)
template <class T, int V = legacy::look(T{3})> int pick(int) { return 1; }
template <class T> int pick(...) { return 2; }
int main() { return pick<legacy::N>(0); }
";
    let root = test_root("wp584-compilers-constexpr");
    let summary = run_with_standard(&root, "40", main, "", &[], &["--judged-control"], STANDARD);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let programs = [root.join("src/m.cpp"), published(&root)];
    let clang = programs.each_ref().map(|main| code(&root, oracle::oracle().link(), main));
    assert_eq!(clang, [Some(1), Some(1)]);
    if let Some(gcc) = gcc("a split function with C linkage") {
        let gcc = programs.each_ref().map(|main| code(&root, with_linker(&gcc), main));
        assert_eq!(gcc, [Some(1), Some(2)]);
    }
}
