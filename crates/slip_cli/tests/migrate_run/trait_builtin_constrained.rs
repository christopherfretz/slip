//! Run-level checks in the judged engine (`--judged-control`) and site ladders
//! (`--site-ladders`) for type-trait builtins querying constrained constructors:
//! the right twin publishes cleanly in both modes and preserves its value on
//! Clang 19 and GCC 13, while a migration where moving into `acme` would shadow
//! the constraint variable never publishes a value-changing image.
use super::one_pass::by_digest;
use super::wp438_judge::run_configured;
use super::wp463_ladders::rows;
use super::*;

const STANDARDS: [&str; 2] = ["c++20", "c++23"];
const ENGINE: &[&str] = &["--judged-control"];
const LADDERS: &[&str] = &["--site-ladders"];

const RIGHT_TWIN: &str = "\
namespace legacy {
constexpr bool cv = true;
template <class T> struct G { G() requires (cv) {} };
}
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<legacy::G<int>>;
int main() { return r; }
";

/// Moving `legacy::G` into `acme` while `acme::cv = false` shadows `legacy::cv`
/// (with `stay legacy::cv` in policy, or without policy): neither engine nor
/// site ladders may publish an image whose exit value changes from 1 to 0.
const SHADOWED_CV: &str = "\
namespace legacy {
constexpr bool cv = true;
template <class T> struct G { G() requires (cv) {} };
}
namespace acme {
constexpr bool cv = false;
}
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<legacy::G<int>>;
int main() { return r; }
";

/// Non-const variable template (no constant evaluated value): stored trait
/// result is the only guard on `dc<G<int>>`.
const SHADOWED_CV_NO_EVAL: &str = "\
namespace legacy {
constexpr bool cv = true;
template <class T> struct G { G() requires (cv) {} };
}
namespace acme {
constexpr bool cv = false;
}
template <class T> bool dc = __is_constructible(T);
int main() { return dc<legacy::G<int>>; }
";

pub(super) fn assert_gcc13_exits(tag: &str, standard: &str, dir: &Path, expected: i32) {
    let mut cmd = oracle::find_subject(&["g++-13"]).map_or_else(
        || proc::program("g++"),
        |gcc| {
            let mut c = gcc.command();
            c.env("PATH", std::env::var_os("PATH").unwrap());
            c
        },
    );
    let prog = dir.join("prog_gcc13");
    let out = cmd
        .arg(format!("-std={standard}"))
        .arg("-w")
        .arg(dir.join("m.cpp"))
        .arg("-o")
        .arg(&prog)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{tag} ({standard}) gcc link failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        proc::program(&prog).status().unwrap().code(),
        Some(expected),
        "{tag} ({standard}) gcc exit"
    );
}

pub(super) fn run_and_check_value(
    tag: &str,
    standard: &str,
    main_src: &str,
    policy: &str,
    options: &[&str],
    expected_exit: i32,
) -> (Value, String) {
    let root = test_root(tag);
    let declared = root.join("declared.decl");
    let opts: Vec<_> =
        options.iter().copied().chain(["--declared", declared.to_str().unwrap()]).collect();
    let flag = format!("-std={standard}");
    let summary = run_configured(&root, "40", main_src, policy, &[], &opts, |db| {
        let raw = fs::read_to_string(db).unwrap();
        fs::write(db, raw.replace("\"-std=c++20\"", &format!("\"{flag}\""))).unwrap();
    });
    let src = root.join("src");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let published = (!patch.is_empty()).then(|| root.join("vfs.json"));
    for (image, vfs) in [("pre", None), ("post", published)] {
        let mut clang = oracle::oracle().link();
        clang.arg(&flag).arg(format!("-I{}", src.display()));
        if let Some(vfs) = vfs {
            clang.arg("-ivfsoverlay").arg(vfs);
        }
        let out = clang.arg(src.join("m.cpp")).arg("-o").arg(root.join("prog")).output().unwrap();
        assert!(
            out.status.success(),
            "{tag} {image}: {}\n{patch}\n{summary:?}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            proc::program(root.join("prog")).status().unwrap().code(),
            Some(expected_exit),
            "{tag} {image}: clang exit changed\n{patch}"
        );
    }
    assert_gcc13_exits(&format!("{tag}-pre"), standard, &src, expected_exit);
    if !patch.is_empty() {
        let patched = root.join("patched");
        fs::create_dir_all(&patched).unwrap();
        fs::copy(src.join("m.cpp"), patched.join("m.cpp")).unwrap();
        let vfs = json::parse(&fs::read(root.join("vfs.json")).unwrap()).unwrap();
        for dir in rows(&vfs, "roots") {
            for file in rows(dir, "contents") {
                let name = get_str(file, "name").unwrap();
                let blob = get_str(file, "external-contents").unwrap();
                fs::copy(blob, patched.join(name)).unwrap();
            }
        }
        assert_gcc13_exits(&format!("{tag}-post"), standard, &patched, expected_exit);
    }
    (summary, patch)
}

#[test]
fn trait_builtin_constrained_ctor_publishes_right_twin_and_preserves_shadowed_value() {
    let _judge = by_digest();
    for standard in STANDARDS {
        for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
            // 1. Right twin publishes cleanly and keeps exit 1 on Clang 19 & GCC 13.
            let right_tag = format!("trait-run-right-{mode}-{standard}");
            let (summary, patch) =
                run_and_check_value(&right_tag, standard, RIGHT_TWIN, "", options, 1);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{right_tag}");
            assert!(!patch.is_empty(), "{right_tag}: right twin must publish");
            assert!(patch.contains("namespace acme"), "{right_tag}:\n{patch}");

            // 2. Shadowed `acme::cv = false` (constexpr & non-const forms):
            //    both modes publish the right image (G moves and its constraint
            //    is qualified to `::legacy::cv`, exit stays 1).
            for (kind, src) in [("constexpr", SHADOWED_CV), ("no-eval", SHADOWED_CV_NO_EVAL)] {
                let tag = format!("trait-run-shadow-{kind}-{mode}-{standard}");
                let (summary, patch) =
                    run_and_check_value(&tag, standard, src, "stay legacy::cv\n", options, 1);
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                assert!(patch.contains("requires (::legacy::cv)"), "{tag}:\n{patch}");
            }
        }
    }
}

#[path = "shadowed_constraint_publishes.rs"]
mod shadowed_constraint_publishes;
