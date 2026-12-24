//! WP-584. KNOWN WRONG, and WP-611 is to treat it: the engine publishes an
//! image that gives another value, and `slip verify` calls it verified.
//!
//! The defaulted `operator==` of a local class looks up the comparison of a
//! member where the class is defined. It finds `operator==(E, E)` through
//! `using namespace legacy;` in the block. Either the operator moves and that
//! directive stays, or the directive goes along and what leads on to the
//! operator stays. The comparison then takes the template of `fb`, and nothing
//! records which function a defaulted comparison calls. The ladder loop
//! publishes the same images. The engine is only run on request.
use super::built::{gcc, with_linker};
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::report;
use super::wp584_compilers::{code_at, published};
use super::*;

/// `E` has no comparison of its own, and `fb` has one that is never right.
const E: &str = "struct E { int v; };
namespace fb { template <class T> bool operator==(const T &, const T &) { return false; } }
";
/// The right comparison, in a namespace that does not move.
const THIRD: &str = "namespace third { inline bool operator==(E, E) { return true; } }\n";
const MOVER: &str = "namespace legacy { inline int f0() { return 0; } }\n";
/// The program returns 7 with the right comparison and 50 with the one of `fb`.
const USE: &str = "int g() {
  using namespace fb; using namespace legacy;
  struct L { E e; bool operator==(const L &) const = default; };
  return L{} == L{} ? 7 : 50;
}
int main() { return g(); }
";

/// Migrates in judged mode. Returns the values before and after, with Clang
/// and then with GCC 14, once `slip verify` has accepted the image whole.
fn migrated(tag: &str, standard: &str, dep: &str, main: &str, policy: &str) -> Vec<i32> {
    let at = format!("wp584-comparisons-{tag}-{standard}");
    let root = test_root(&at);
    let main = format!("#include \"dep/dep.h\"\n{main}{USE}");
    let declared = root.join("declared.decl");
    let options = ["--judged-control", "--declared", declared.to_str().unwrap()];
    let dep = [("dep/dep.h", dep)];
    let summary = run_with_standard(&root, "40", &main, policy, &dep, &options, standard);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}: {summary:?}");
    let control = report(&summary).get("judged_control").unwrap();
    assert_eq!(get_str(control, "stop"), Some("published"), "{at}: {control:?}");
    let image = published(&root);
    verified(&at, &root, &declared, &image);
    let programs = [root.join("src/m.cpp"), image];
    let clang = programs.iter().map(|main| code_at(standard, &root, oracle::oracle().link(), main));
    let mut codes: Vec<_> = clang.map(Option::unwrap).collect();
    if let Some(gcc) = gcc("a defaulted comparison") {
        let gcc = programs.iter().map(|main| code_at(standard, &root, with_linker(&gcc), main));
        codes.extend(gcc.map(Option::unwrap));
    }
    codes
}

/// `slip verify` on a fresh parse of the sources and on the image as files.
pub(super) fn verified(at: &str, root: &Path, declared: &Path, image: &Path) {
    let (src, post, store) = (root.join("src"), root.join("post"), root.join("verify-store"));
    fs::create_dir_all(post.join("dep")).unwrap();
    fs::copy(image, post.join("m.cpp")).unwrap();
    fs::copy(src.join("dep/dep.h"), post.join("dep/dep.h")).unwrap();
    let run = |command: &[&str], paths: &[(&str, &Path)]| {
        let mut args = os(command);
        for &(flag, path) in paths {
            args.extend([flag.into(), path.into()]);
        }
        let (code, out, err) = run_slip_env(&args, None);
        assert_eq!(code, 0, "{at}: {out}\n{err}");
        out
    };
    let (cdb, dep) = (src.join("compile_commands.json"), src.join("dep"));
    let sources: [(&str, &Path); 4] =
        [("--db", &cdb), ("--store", &store), ("--owned", &src), ("--readonly", &dep)];
    let out = run(&["parse", "-j", "1"], &sources);
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim();
    let report = root.join("verify.json");
    let paths: [(&str, &Path); 5] = [
        ("--store", &store),
        ("--declared", declared),
        ("--root", &src),
        ("--post", &post),
        ("--report", &report),
    ];
    run(&["verify", "-j", "1", "--plan", plan], &paths);
    let report = json::parse(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{at}");
    let findings = get_field(&report, "findings").unwrap();
    assert_eq!(get_field(findings, "groups"), Some(&Value::Array(vec![])), "{at}");
}

#[test]
fn wp584_known_wrong_a_defaulted_comparison_takes_another_operator() {
    let directive = "namespace legacy { using namespace third; }\n";
    let using = "namespace legacy { using third::operator==; }\n";
    let operator = "namespace legacy { inline bool operator==(E, E) { return true; } }\n";
    let stayer = "namespace legacy { inline bool operator==(E, E) { return true; } int s(); }\n";
    let old = "#pragma once\nnamespace legacy { struct Dep { int v; }; }\n";
    let with = |parts: &[&str]| parts.concat();
    let programs = [
        // The directive that leads on to the operator stays.
        ("directive", String::new(), with(&[E, THIRD, MOVER, directive]), ""),
        ("directive-dep", with(&[E, THIRD, directive]), MOVER.to_owned(), ""),
        // The same with the using-declaration of a dependency.
        ("using-dep", with(&[E, THIRD, using]), MOVER.to_owned(), ""),
        // The operator moves. A function, or a dependency, keeps the old
        // namespace open, and the directive in the block stays with it.
        ("stayer", String::new(), with(&[E, stayer]), "stay legacy::s\n"),
        ("dependency", old.to_owned(), with(&[E, operator]), ""),
    ];
    // The using-declaration moves along, and the image is right.
    let twin = with(&[E, THIRD, MOVER, using]);
    for standard in ["c++20", "c++23"] {
        for (tag, dep, main, policy) in &programs {
            let codes = migrated(tag, standard, dep, main, policy);
            assert!(codes.chunks(2).all(|c| c == [7, 50]), "{tag} {standard}: {codes:?}");
        }
        let codes = migrated("using", standard, "", &twin, "");
        assert!(codes.iter().all(|&code| code == 7), "using {standard}: {codes:?}");
    }
}
