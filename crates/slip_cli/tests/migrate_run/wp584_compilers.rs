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
//! the overload either: verify cannot decide the lambda. In the closed world
//! the compiler of the database decides it (WP-794). Without a lambda every
//! mode publishes the image (`explicit_constraint` and `explicit_deduction` of
//! `common/failed_lookup.rs`).
//!
//! No mode publishes the first two now, and not because of the overload: the
//! block's directive is redirected to a namespace that a dependency opens too,
//! and verify rejects that (WP-602, `spec/verify.md` §8). So the twins on which
//! the compilers agree are lost with them. WP-613 is to bring them back. With
//! the engine `f` then stays (WP-636), and nothing is left to publish. Verify
//! still cannot decide the lambda in the array bound, but no edit reaches it
//! (WP-623).
use super::built::{gcc, with_linker};
use super::emitted_images::{Compiler, compiled_by, gccs};
use super::equal_undecided::{NOT_CLOSED, OTHER};
use super::wp438_judge::{run_fixture, run_text, run_with_standard};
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

pub(super) fn movers(summary: &Value) -> Option<u64> {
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
    let _back_out = back_out::back_out();
    limit("requires", REQUIRES);
}

#[test]
fn wp584_limit_two_compilers_that_disagree_on_a_deduction() {
    let _back_out = back_out::back_out();
    limit("decltype", DECLTYPE);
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

/// The closed-world rows of [`INSIDE`]: a database that names Clang, and one that
/// names GCC 14. A `wrong` program returns `by_gcc` after the move with GCC.
fn inside_in_the_closed_world(
    at: &str,
    standard: &str,
    dep: &str,
    (wrong, by_gcc): (bool, i32),
    gccs: &[Compiler],
) {
    let ends = |root: &Path, text: &Path, by_gcc: i32| {
        let clang = oracle::oracle().link();
        assert_eq!(code_at(standard, root, clang, text), Some(7), "{at}");
        for gcc in gccs {
            if gcc.name != "gcc-13" {
                let code = code_at(standard, root, (gcc.build)(), text);
                assert_eq!(code, Some(by_gcc), "{at}");
                continue;
            }
            let mut gcc = (gcc.build)();
            gcc.arg(format!("-std={standard}")).arg("-I").arg(root.join("src"));
            let out = gcc.arg("-fsyntax-only").arg(text).output().unwrap();
            let said = String::from_utf8_lossy(&out.stderr);
            let why = "parameter not permitted in this context";
            assert!(!out.status.success() && said.contains(why), "{at}: {said}");
        }
    };
    let clang = oracle::oracle().as_command_word().to_owned();
    let gcc = gccs.iter().find(|gcc| gcc.name == "gcc-14");
    let databases = [Some(clang), gcc.map(|gcc| gcc.path.clone())];
    for (of_gcc, compiler) in databases.into_iter().enumerate() {
        let Some(compiler) = compiler else { continue };
        for mode in ["--judged-control", "--site-ladders"] {
            let at = format!("{at}-closed-{of_gcc}{mode}");
            let root = test_root(&at);
            let extra = [("dep/dep.h", dep)];
            let options = (&[mode, "--closed-world"][..], standard);
            let summary = run_fixture(&root, "40", INSIDE, "", &extra, options, |db| {
                compiled_by(db, compiler.to_str().unwrap());
            });
            let stop = get_str(&summary, "stop_reason").unwrap();
            ends(&root, &root.join("src/m.cpp"), 7);
            if of_gcc == 1 && wrong {
                let patch = fs::read_to_string(root.join("final.patch"));
                assert_eq!(patch.unwrap_or_default(), "", "{at}");
                let judged = mode == "--judged-control";
                let refused = if judged { "base_verified" } else { "reader_not_accepted" };
                assert_eq!(stop, refused, "{at}");
                let [reader] = rows(&summary, "unconfirmed") else { panic!("{at}") };
                // Which instruction differs first is the machine's.
                let reason = get_str(reader, "reason").unwrap();
                assert!(reason.starts_with(OTHER), "{at}: {reason}");
            } else {
                assert_eq!((stop, movers(&summary)), ("refusal_free", Some(2)), "{at}");
                ends(&root, &published(&root), by_gcc);
            }
        }
    }
}

/// A second judge that is another compiler than the database names. The run ends
/// for that, before it compiles anything: GCC 14 takes the source.
fn a_second_judge_of_another_family(at: &str, standard: &str, dep: &str, gccs: &[Compiler]) {
    let written = oracle::oracle().as_command_word().display().to_string();
    for gcc in gccs {
        let named = format!("{written}={}", gcc.path.display());
        for mode in ["--judged-control", "--site-ladders"] {
            let at = format!("{at}-{}{mode}", gcc.name);
            let root = test_root(&at);
            let extra = [("dep/dep.h", dep)];
            let options = [mode, "--closed-world", "--compiler", &named];
            let options = (&options[..], standard);
            let (code, said) = run_text(&root, "40", INSIDE, "", &extra, options, |_| {});
            assert_eq!(code, 3, "{at}: {said}");
            let why = format!("`--compiler {named}`: another compiler than ");
            let release = format!("; `--allow-not-compiled={written}` takes it");
            assert!(said.contains(&why) && said.contains(&release), "{at}: {said}");
            for file in ["final.patch", "summary.json", "vfs.json"] {
                assert!(!root.join(file).exists(), "{at}: {file}");
            }
        }
    }
}

/// The limit where a mode still publishes: the ordinary run, whose image gives
/// 50 with GCC. That is the old loop's, and no package owns it.
///
/// With `k` the image is WRONG with GCC, 50 and not 7, and right with Clang.
/// Its twin is right with both. The engine and the ladders publish neither, for
/// the same rows: verify cannot decide the lambda in the array bound. So
/// their refusal does not show that they see the fault.
///
/// The rows are equal in both images, so in the closed world a compiler decides
/// (`spec/landed/migrate/WP-794.md`). A database that names GCC 14 refuses the
/// program and lets the twin through; one that names Clang publishes both. The
/// database's compiler decides; a product built by another compiler than the
/// database names is outside the closed world. There GCC 14 gives 50 for the
/// program, and GCC 13 rejects the source as well as the image.
#[test]
fn wp584_limit_two_compilers_that_disagree_in_the_moving_namespace() {
    let _back_out = back_out::back_out();
    let gcc = gcc("the two-compiler limit in the moving namespace");
    let others = gccs("another compiler than the database names");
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
            let reason = ["reason", "detail"].map(|key| get_str(reason, key).unwrap());
            assert_eq!(reason, ["undecided", NOT_CLOSED], "{at}");

            inside_in_the_closed_world(&at, standard, &dep, (name == "k", by_gcc), &others);
            a_second_judge_of_another_family(&at, standard, &dep, &others);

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
