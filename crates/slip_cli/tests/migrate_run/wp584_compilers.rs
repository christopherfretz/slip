//! WP-584. STATED LIMITS, not wanted behaviour: where two compilers give
//! one program two meanings, Slip judges by the front end's reading.
//!
//! In the first two tests a braced list meets two overloads, and the parameter class of one has only
//! an explicit constructor for it. By [over.match.list]/1 and CWG 2856 both
//! count, so the call is ambiguous. GCC 14 does that. Clang 19, and with it
//! the front end, drops the explicit one and selects the other.
use super::built::{gcc, with_linker};
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::{report, rows};
use super::wp584_operators::judged_image;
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
/// the two compilers disagree on the image, else they agree.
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
        let source = root.join("src/m.cpp");
        let clang = || oracle::oracle().link();
        assert_eq!(code(&root, clang(), &source), Some(7), "{at}");
        if let Some(gcc) = gcc {
            assert_eq!(code(&root, with_linker(gcc), &source), Some(7), "{at}");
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
        assert_eq!(code(&root, clang(), &image), Some(7), "{at}");
        if let Some(gcc) = gcc {
            assert_eq!(code(&root, with_linker(gcc), &image), Some(by_gcc), "{at}");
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

/// The first image moves the declaration of `hv` and leaves its definition.
/// With C linkage they are still one function, but GCC finds no body for it
/// in a constant expression, drops the overload and gives another value. The
/// unit of `hv` holds its namespaces (WP-622), so the judge refuses the image.
#[test]
fn wp584_a_split_constexpr_c_function_is_not_published() {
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
    let gcc = gcc("a split function with C linkage");
    for standard in ["c++20", "c++23"] {
        let root = test_root(&format!("wp584-compilers-constexpr-{standard}"));
        let options = &["--judged-control"];
        let summary = run_with_standard(&root, "40", main, "", &[], options, standard);
        assert_eq!(get_str(&summary, "stop_reason"), Some("rejected"), "{standard}");
        assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap_or_default(), "");
        let control = report(&summary).get("judged_control").unwrap();
        let [reader] = rows(control.get("unpublished").unwrap(), "readers") else {
            panic!("{standard}: {control:?}")
        };
        let reasons: Vec<_> = rows(reader, "rows").iter().map(|r| get_str(r, "reason")).collect();
        assert_eq!(reasons, [Some("finding"), Some("split")], "{standard}");

        let programs = [root.join("src/m.cpp"), judged_image(&root, &summary).join("m.cpp")];
        let values = |compiler: &dyn Fn() -> Command| {
            programs.each_ref().map(|main| code_at(standard, &root, compiler(), main))
        };
        assert_eq!(values(&|| oracle::oracle().link()), [Some(1), Some(1)], "{standard}");
        if let Some(gcc) = &gcc {
            assert_eq!(values(&|| with_linker(gcc)), [Some(1), Some(2)], "{standard}");
        }
    }
}
