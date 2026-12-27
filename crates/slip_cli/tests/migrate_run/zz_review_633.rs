//! Review probes of WP-793. Each test states what a run should do.

use super::unplanned_reader::{MODES, STANDARDS, run_files, value_of, verified};
use super::*;

fn migrate(
    name: &str,
    files: &[(&'static str, String)],
    units: &[&str],
    policy: &str,
    moved: &str,
) {
    for std in STANDARDS {
        for mode in MODES {
            let tag = format!("zz-{name}-{}-{}", mode.0, &std[3..]);
            let (root, summary, patch) = run_files(&tag, files, policy, mode, std);
            assert!(
                patch.contains(moved),
                "{tag}: {:?}\n{patch}",
                get_str(&summary, "stop_reason")
            );
            let before = value_of(&root, "src", units, std);
            let image = root.join("image");
            for (path, _) in files {
                let to = image.join(path);
                fs::create_dir_all(to.parent().unwrap()).unwrap();
                fs::copy(root.join("src").join(path), to).unwrap();
            }
            let mut tool = proc::tool("patch");
            tool.args(["-s", "-p0", "-d"]).arg(&image).arg("-i").arg(root.join("final.patch"));
            assert!(tool.status().unwrap().success(), "{tag}");
            assert_eq!(value_of(&root, "image", units, std), before, "{tag}\n{patch}");
            verified(&root, &summary, false, &tag);
        }
    }
}

/// `using std::swap;` stands in both namespaces. `four.cpp` has nothing to do
/// with it, or with what stays: its class moves.
#[test]
fn zz_an_import_that_both_namespaces_hold_loses_no_unrelated_unit() {
    let late = |root: &str, f: &str| {
        format!(
            "#define MORE\n#define NS {root}\n#include \"o.h\"\n\
             int {f}() {{ {root}::Late o{{1}}; return o.n; }}\n"
        )
    };
    let files = [
        ("dep/dep.h", "#pragma once\n#include <utility>\nnamespace acme { using std::swap; }\n".to_owned()),
        (
            "o.h",
            "namespace legacy { struct Own { int n; }; }\n\
             #ifdef MORE\nnamespace NS { struct Late { int n; }; }\n#endif\n"
                .to_owned(),
        ),
        (
            "m.cpp",
            "#include \"dep/dep.h\"\n#include \"o.h\"\nnamespace legacy {\nusing std::swap;\n\
             template <class C> int zip(const C &) { return 4; }\n\
             template <class T> int go(const T &v) { return legacy::zip(v); }\n}\n\
             int two();\nint three();\nint four();\nint main() { legacy::Own o{2}; \
             return o.n + two() + three() + four() + legacy::go(0); }\n"
                .to_owned(),
        ),
        ("two.cpp", late("legacy", "two")),
        ("three.cpp", late("other", "three")),
        (
            "four.cpp",
            "namespace legacy { struct Far { int n; }; }\nint four() { return legacy::Far{4}.n; }\n"
                .to_owned(),
        ),
    ];
    let units = ["m.cpp", "two.cpp", "three.cpp", "four.cpp"];
    migrate("swap", &files, &units, "", "+++ four.cpp");
}

/// The function that the using-declaration names is in an inline namespace of
/// the destination.
#[test]
fn zz_a_member_of_an_inline_namespace_is_a_member_of_the_destination() {
    let files = [
        (
            "dep/dep.h",
            "#pragma once\nnamespace acme { struct Opt { int v; };\n\
             inline namespace v1 { inline int f(int v) { return v + 1; } } }\n"
                .to_owned(),
        ),
        ("opt.h", "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy { struct Opt { int n; }; }\n".to_owned()),
        (
            "m.cpp",
            "#include \"opt.h\"\nnamespace legacy {\nusing acme::f;\nstruct Token {};\n\
             template <class C> int zip(const C &c) { return c + 4; }\n\
             template <class T> int go(const T &v) { return legacy::zip(v) + f(1); }\n}\n\
             int two();\nint main() { return legacy::go(3) + two(); }\n"
                .to_owned(),
        ),
        (
            "two.cpp",
            "#include \"opt.h\"\nint two() { legacy::Opt o{2}; acme::Opt p{1}; return o.n + p.v; }\n".to_owned(),
        ),
    ];
    migrate("inline", &files, &["m.cpp", "two.cpp"], "stay legacy::Opt\n", "acme::go(3)");
}
