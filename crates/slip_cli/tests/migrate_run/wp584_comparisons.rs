//! WP-584 with WP-611: an image in which a defaulted comparison takes another
//! operator is published by no mode. The value would change from 7 to 50, with
//! Clang 19, GCC 13 and GCC 14.
//!
//! The defaulted `operator==` of a local class looks up the comparison of a
//! member where the class is defined. It finds `operator==(E, E)` through
//! `using namespace legacy;` in the block. Either the operator moves and that
//! directive stays, or the directive goes along and what leads on to the
//! operator stays. The comparison would then take the template of `fb`. Before
//! WP-611 no unit said which function a defaulted comparison calls, and
//! `slip verify` called each image verified.
use super::built::{gcc, with_linker};
use super::wp438_judge::{run_that_stops, run_with_standard};
use super::wp463_ladders::{report, rows};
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

/// The summary and the patch of a run with `options`, and the values of the
/// program with Clang and then with GCC 14.
fn migrate(
    at: &str,
    standard: &str,
    (dep, main, policy): (&str, &str, &str),
    options: &[&str],
    stops: bool,
) -> (Value, String, Vec<i32>) {
    let root = test_root(at);
    let main = format!("#include \"dep/dep.h\"\n{main}{USE}");
    let files = [("dep/dep.h", dep)];
    let summary = if stops {
        run_that_stops(&root, &main, policy, &files, options, standard)
    } else {
        let limit = if options.is_empty() { "" } else { "40" };
        run_with_standard(&root, limit, &main, policy, &files, options, standard)
    };
    let main = root.join("src/m.cpp");
    let mut codes = vec![code_at(standard, &root, oracle::oracle().link(), &main).unwrap()];
    codes.extend(
        gcc("a defaulted comparison")
            .map(|gcc| code_at(standard, &root, with_linker(&gcc), &main).unwrap()),
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    (summary, patch, codes)
}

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
fn verified(at: &str, root: &Path, declared: &Path, image: &Path) {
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
fn wp584_a_defaulted_comparison_that_would_take_another_operator_is_not_published() {
    let _back_out = back_out::back_out();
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
            for (mode, options) in [
                ("engine", &["--judged-control"][..]),
                ("ladders", &["--site-ladders"]),
                ("ordinary", &[]),
            ] {
                let at = format!("wp584-comparisons-{tag}-{standard}-{mode}");
                // The gate rejects the unit, and the next round does not find
                // the read-only header's using-declaration.
                let stops = (*tag, mode) == ("using-dep", "ordinary");
                let (summary, patch, codes) =
                    migrate(&at, standard, (dep, main, policy), options, stops);
                assert!(codes.iter().all(|&code| code == 7), "{at}: {codes:?}");
                assert_eq!(patch, "", "{at}");
                if stops {
                    assert_eq!(get_str(&summary, "stop_reason"), Some("fold_error"), "{at}");
                }
                if mode == "engine" {
                    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{at}");
                    let control = report(&summary).get("judged_control").unwrap();
                    let first = &rows(control, "stays")[0];
                    let [reader] = rows(first.get("unpublished").unwrap(), "readers") else {
                        panic!("{at}: {control:?}")
                    };
                    let [row] = rows(reader, "rows") else { panic!("{at}: {reader:?}") };
                    let kind = get_str(get_field(row, "evidence").unwrap(), "kind");
                    assert_eq!(
                        (get_str(row, "reason"), kind),
                        (Some("finding"), Some("DerivedChanged")),
                        "{at}"
                    );
                }
            }
        }
        let codes = migrated("using", standard, "", &twin, "");
        assert!(codes.iter().all(|&code| code == 7), "using {standard}: {codes:?}");
    }
}
