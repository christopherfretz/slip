//! WP-584. A STATED LIMIT, not wanted behaviour: where two compilers give
//! one program two meanings, Slip judges by the front end's reading.
//!
//! A braced list meets two overloads, and the parameter class of one has only
//! an explicit constructor for it. By [over.match.list]/1 and CWG 2856 both
//! count, so the call is ambiguous. GCC 14 does that. Clang 19, and with it
//! the front end, drops the explicit one and selects the other.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::{report, rows};
use super::*;
use std::io::Write as _;
use std::process::Command;

/// The members of `X`, the members of `Y`, and the list that is passed.
const LISTS: [(&str, &str, &str); 2] =
    [("explicit constexpr X() {}", "", "{}"), ("explicit constexpr X(int) {}", "int a;", "{1}")];

/// A constraint: C++20 and later.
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
/// The same question as a deduction failure, for C++17 too.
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

/// GCC of one major version, if the host has it.
pub(super) fn gcc_of(major: &str) -> Option<oracle::Subject> {
    oracle::find_subject(&[&format!("g++-{major}"), "g++"]).filter(|gcc| {
        let out = gcc.command().arg("-dumpversion").output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().split('.').next() == Some(major)
    })
}

/// GCC 14, or `None` with a message that the test harness does not capture.
/// The gate has the compiler (`SLIP_REQUIRE_ALL=1`), so it fails there.
/// `what` is the test that does without it.
pub(super) fn gcc(what: &str) -> Option<oracle::Subject> {
    let found = gcc_of("14");
    if found.is_none() {
        let gate = std::env::var_os("SLIP_REQUIRE_ALL").is_some_and(|v| v == "1");
        assert!(!gate, "no g++ 14 on PATH (SLIP_REQUIRE_ALL=1)");
        let said = format!("\n*** SKIPPED: {what}, the GCC half. No g++ 14 on PATH. ***\n");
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

/// Builds `main` with one compiler and gives the exit code of the program, or
/// what the compiler says when it does not build.
pub(super) fn built(
    root: &Path,
    mut compiler: Command,
    standard: &str,
    main: &Path,
) -> Result<i32, String> {
    compiler.arg(format!("-std={standard}")).arg("-w").arg("-I").arg(root.join("src"));
    let out = compiler.arg(main).arg("-o").arg(root.join("prog")).output().unwrap();
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    Ok(proc::program(root.join("prog")).status().unwrap().code().unwrap())
}

/// [`built`] for a program that every compiler builds.
fn code(root: &Path, compiler: Command, standard: &str, main: &Path) -> i32 {
    built(root, compiler, standard, main).unwrap()
}

/// The one changed file of the published image, as a file beside the sources.
pub(super) fn published(root: &Path) -> PathBuf {
    let image = root.join("image.cpp");
    let vfs = fs::read_to_string(root.join("vfs.json")).unwrap();
    let [_, contents] = vfs.split("\"external-contents\": \"").collect::<Vec<_>>()[..] else {
        panic!("not one changed file: {vfs}")
    };
    fs::copy(contents.split('"').next().unwrap(), &image).unwrap();
    image
}

/// The read-only `acme` has a function that is named `k` or not. With `k`
/// the two compilers disagree on the image, else they agree.
fn limit(tag: &str, standard: &str, main: &str) {
    let gcc = gcc("wp584 two-compiler limit");
    for (i, (x, y, list)) in LISTS.iter().enumerate() {
        let main = &main.replace("LIST", list);
        let dep = |name: &str| {
            format!(
                "struct X {{ {x} }};\nstruct Y {{ {y} }};\n\
                 namespace acme {{ constexpr int {name}(X, int) {{ return 9; }} }}\n"
            )
        };
        disagree(&format!("{tag}-{i}-k"), standard, main, &dep("k"), gcc.as_ref(), 50);
        disagree(&format!("{tag}-{i}-other"), standard, main, &dep("other"), gcc.as_ref(), 7);
    }
}

fn disagree(
    tag: &str,
    standard: &str,
    main: &str,
    dep: &str,
    gcc: Option<&oracle::Subject>,
    by_gcc: i32,
) {
    for mode in [&[][..], &["--site-ladders"], &["--judged-control"]] {
        let at = format!("wp584-compilers-{tag}-{standard}{}", mode.concat());
        let root = test_root(&at);
        let extra = [("dep/dep.h", dep)];
        let summary = run_with_standard(&root, "40", main, "", &extra, mode, standard);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        let source = root.join("src/m.cpp");
        let clang = || oracle::oracle().link();
        assert_eq!(code(&root, clang(), standard, &source), 7, "{at}");
        if let Some(gcc) = gcc {
            assert_eq!(code(&root, with_linker(gcc), standard, &source), 7, "{at}");
        }
        if !mode.is_empty() {
            // Not a detection: verify has no answer for the reader, and none
            // for the program on which both compilers agree.
            assert!(patch.is_empty(), "{at}: {patch}");
            let engine = mode == ["--judged-control"];
            let stop = if engine { "rejected" } else { "reader_not_accepted" };
            assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{at}");
            if engine {
                let control = report(&summary).get("judged_control").unwrap();
                let readers = rows(control.get("unpublished").unwrap(), "readers");
                let rows: Vec<_> = readers.iter().flat_map(|r| rows(r, "rows")).collect();
                let kind = |r| get_str(get_field(r, "evidence").unwrap(), "kind");
                assert!(!rows.is_empty(), "{at}");
                assert!(rows.iter().all(|r| kind(r) == Some("DerivedIndeterminate")), "{rows:?}");
            }
            continue;
        }
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}");
        let image = published(&root);
        assert!(fs::read_to_string(&image).unwrap().contains("using namespace acme"), "{at}");
        assert_eq!(code(&root, clang(), standard, &image), 7, "{at}");
        if let Some(gcc) = gcc {
            assert_eq!(code(&root, with_linker(gcc), standard, &image), by_gcc, "{at}");
        }
    }
}

#[test]
fn wp584_limit_two_compilers_that_disagree_on_a_constraint() {
    for standard in ["c++20", "c++23"] {
        limit("requires", standard, REQUIRES);
    }
}

#[test]
fn wp584_limit_two_compilers_that_disagree_on_a_deduction() {
    for standard in ["c++17", "c++20", "c++23"] {
        limit("decltype", standard, DECLTYPE);
    }
}
