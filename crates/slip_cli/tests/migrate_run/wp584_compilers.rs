//! WP-584. STATED LIMITS, not wanted behaviour: where two compilers give
//! one program two meanings, Slip judges by the front end's reading.
//!
//! In the first two tests a braced list meets two overloads, and the
//! parameter class of one has only an explicit constructor for it. By
//! [over.match.list]/1 and CWG 2856 both count, so the call is ambiguous. GCC 14
//! does that. Clang 19, and with it the front end, drops the explicit one and
//! selects the other.
//!
//! No mode publishes the first two now, and not because of the overload: the
//! block's directive is redirected to a namespace that a dependency opens too,
//! and verify rejects that (WP-602, `spec/verify.md` §8). So the twins on which
//! the compilers agree are lost with them. WP-613 is to bring them back.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::{report, rows};
use super::*;
use std::io::Write as _;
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

/// GCC 14, or `None` with a message that the test harness does not capture.
/// The gate has the compiler (`SLIP_REQUIRE_ALL=1`), so it fails there.
pub(super) fn gcc() -> Option<oracle::Subject> {
    let found = oracle::find_subject(&["g++-14", "g++"]).filter(|gcc| {
        let out = gcc.command().arg("-dumpversion").output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().split('.').next() == Some("14")
    });
    if found.is_none() {
        let gate = std::env::var_os("SLIP_REQUIRE_ALL").is_some_and(|v| v == "1");
        assert!(!gate, "no g++ 14 on PATH (SLIP_REQUIRE_ALL=1)");
        let said =
            "\n*** SKIPPED: wp584 two-compiler limit, the GCC half. No g++ 14 on PATH. ***\n";
        std::io::stderr().write_all(said.as_bytes()).unwrap();
    }
    found
}

/// GCC looks for the linker on `PATH`.
pub(super) fn with_linker(gcc: &oracle::Subject) -> Command {
    let mut command = gcc.command();
    command.env("PATH", std::env::var_os("PATH").unwrap());
    command
}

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
/// the two compilers disagree on the moved program, else they agree.
fn limit(tag: &str, main: &str) {
    let gcc = gcc();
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

/// The published `m.cpp`, the only file that these runs change.
pub(super) fn published(root: &Path) -> PathBuf {
    let image = root.join("image.cpp");
    let vfs = fs::read_to_string(root.join("vfs.json")).unwrap();
    let vfs = vfs.split("\"external-contents\": \"").nth(1).unwrap();
    fs::copy(vfs.split('"').next().unwrap(), &image).unwrap();
    image
}

fn disagree(tag: &str, main: &str, dep: &str, gcc: Option<&oracle::Subject>, by_gcc: i32) {
    for mode in [&[][..], &["--site-ladders"], &["--judged-control"]] {
        let at = format!("wp584-compilers-{tag}{}", mode.concat());
        let root = test_root(&at);
        let extra = [("dep/dep.h", dep)];
        let summary = run_with_standard(&root, "40", main, "", &extra, mode, STANDARD);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        assert!(patch.is_empty(), "{at}: {patch}");
        let stop = get_str(&summary, "stop_reason").unwrap();
        if mode == ["--judged-control"] {
            assert_eq!(stop, "rejected", "{at}");
            let control = report(&summary).get("judged_control").unwrap();
            let readers = rows(control.get("unpublished").unwrap(), "readers");
            let rows: Vec<_> = readers.iter().flat_map(|r| rows(r, "rows")).collect();
            let kind = |r| get_str(get_field(r, "evidence").unwrap(), "kind");
            assert!(!rows.is_empty(), "{at}");
            assert!(rows.iter().all(|r| kind(r) == Some("Changed")), "{at}: {rows:?}");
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
fn wp584_limit_two_compilers_that_disagree_on_a_deduction() {
    limit("decltype", DECLTYPE);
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
    if let Some(gcc) = gcc() {
        let gcc = programs.each_ref().map(|main| code(&root, with_linker(&gcc), main));
        assert_eq!(gcc, [Some(1), Some(2)]);
    }
}
