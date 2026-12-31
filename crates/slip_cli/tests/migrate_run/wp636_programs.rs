//! WP-636. One unit cannot move: a macro names it as the qualifier of its
//! definition. The run published nothing. Now that unit stays, and all others
//! move, in the same file, in the files that share a header with it, and in those
//! that use it. A unit that names what a read-only file adds to a namespace stayed
//! too. Since WP-896 the name is written with its path, and the unit moves.
use super::one_pass::by_digest;
use super::wp571_split::{listed_first, migrate_at};
use super::wp584_operators::write_image;
use super::wp636_stays::{gccs, same_value, stays};
use super::*;

const K: &str = "#pragma once
namespace legacy { inline int k() { return 4; } struct T { int v = 0; }; }\n";
const F: &str = "#define B(N) namespace legacy { } int N::f() { return 3; }
namespace legacy { int f(); }\nB(legacy)\n";
const S: &str = "#pragma once
namespace legacy { struct S { int v; int m(); }; struct Q { int q; }; }\n";
const M: &str = "#include \"s.h\"
#define B(N) namespace legacy { } int N::S::m() { return v; }
B(legacy)\nnamespace legacy { int w() { return 0; } }\n";
const USES_M: &str = "#include \"s.h\"\n#include \"k.h\"
namespace legacy { int z(S s) { return s.m(); } }
int main() { return legacy::z(legacy::S{3}) + legacy::k() - 7; }\n";

struct Program {
    name: &'static str,
    main: &'static str,
    extra: &'static [(&'static str, &'static str)],
    value: i32,
    /// The unit that a judgment makes stay. None where the engine writes the path
    /// of the name that the read-only file hides (WP-896).
    stays: Option<&'static str>,
    movers: usize,
}

const PROGRAMS: [Program; 7] = [
    Program {
        name: "header-wide",
        main: "#include \"k.h\"\n#define B(N) namespace legacy { } int N::f() { return 3; }
namespace legacy { int f(); }\nB(legacy)
int main() { return legacy::f() + legacy::k(); }\n",
        extra: &[("k.h", K)],
        value: 7,
        stays: Some("legacy::f()"),
        movers: 2,
    },
    Program {
        name: "apart",
        main: "#include \"k.h\"\nnamespace legacy { int z() { return 0; } }
int main() { return 3 + legacy::k() + legacy::z(); }\n",
        extra: &[("k.h", K), ("a.cpp", F)],
        value: 7,
        stays: Some("legacy::f()"),
        movers: 3,
    },
    Program {
        name: "used-by-another",
        main: "#include \"k.h\"\nnamespace legacy { int f(); int z() { return 0; } }
int main() { return legacy::f() + legacy::k() + legacy::z(); }\n",
        extra: &[("k.h", K), ("a.cpp", F)],
        value: 7,
        stays: Some("legacy::f()"),
        movers: 3,
    },
    Program {
        name: "shared-header",
        main: "#include \"h.h\"\n#include \"k.h\"\nnamespace legacy { int z() { return 0; } }
int main() { return legacy::f() + legacy::k() - 7; }\n",
        extra: &[
            ("k.h", K),
            ("h.h", "#pragma once\nnamespace legacy { int f(); struct Q { int q; }; }\n"),
            (
                "a.cpp",
                "#include \"h.h\"\n#include \"k.h\"
#define B(N) namespace legacy { } int N::f() { return 3; }
B(legacy)\nnamespace legacy { int w() { return 0; } }\n",
            ),
        ],
        value: 0,
        stays: Some("legacy::f()"),
        movers: 5,
    },
    Program {
        name: "third-unit",
        main: USES_M,
        extra: &[
            ("k.h", K),
            ("s.h", S),
            ("a.cpp", M),
            ("p.h", "#pragma once\nnamespace legacy { inline int p() { return 4; } }\n"),
            (
                "n.cpp",
                "#include \"k.h\"\n#include \"p.h\"
namespace legacy { int y() { return p() + k() - 8; } }\n",
            ),
        ],
        value: 0,
        stays: Some("legacy::S"),
        movers: 7,
    },
    Program {
        name: "read-only-function",
        main: "#include \"dep/dep.h\"\nnamespace ext { inline int a() { return 4; } }
namespace legacy { int u() { return ext::a(); } }\n// apart\n// apart
namespace legacy { int k() { return 0; } }
int main() { return legacy::u() + legacy::k(); }\n",
        extra: &[("dep/dep.h", EXT)],
        value: 4,
        stays: None,
        movers: 2,
    },
    Program {
        name: "read-only-enum",
        main: "#include \"dep/dep.h\"
namespace ext { enum E { a = 4 }; }
namespace legacy { int u() { return static_cast<int>(ext::a); } }\n// apart\n// apart
namespace legacy { int k() { return 0; } }
int main() { return legacy::u() + legacy::k(); }\n",
        extra: &[("dep/dep.h", EXT)],
        value: 4,
        stays: None,
        movers: 2,
    },
];

const EXT: &str = "#pragma once
namespace acme { namespace ext { inline int z() { return 9; } } }\n";

/// At C++17, C++20 and C++23, linked by Clang and GCC before and after. What stays for an
/// opening that is not written has to be declared (WP-980).
#[test]
fn wp636_one_unit_stays_and_the_other_files_move() {
    let _judge = by_digest();
    for standard in ["c++17", "c++20", "c++23"] {
        for p in PROGRAMS {
            let tag = format!("programs-{}", p.name);
            let judged = ["--judged-control"];
            let declared = p.stays.map_or_else(String::new, |unit| {
                let (first, lines) =
                    listed_first(standard, &tag, p.main, p.extra, "", &judged, &[unit]);
                assert_eq!(stays(&first), [(vec![unit], "opening", vec![])], "{tag}");
                lines
            });
            let run = migrate_at(standard, &tag, p.main, p.extra, &declared, &judged, None);
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            assert!(stays(&run.summary).is_empty(), "{tag}: {:?}", run.summary);
            assert_eq!(run.side("movers").len(), p.movers, "{tag}");
            same_value(standard, &run.root, &run.summary, p.value);
        }
    }
}

/// STATED LIMIT, not wanted behaviour, and older than the stays. `f` stays,
/// and the name in its attribute is written qualified. Clang takes that, GCC
/// wants an identifier there, so the image does not build with GCC. The same
/// text is written without the engine if a policy line keeps `f`.
#[test]
fn wp636_limit_a_name_in_a_cleanup_attribute_is_written_qualified() {
    let _back_out = back_out::back_out();
    let dep = "#pragma once
namespace legacy { struct B { char c[4]; }; }
namespace acme { struct B { char c[5]; }; }
#define SIZE() ((int)sizeof(B))
";
    let main = "#include \"dep/dep.h\"
int seen = 0;
void done(int *) { seen = 40; }
namespace legacy { void done(int *) { seen = 1; }
int f() { { __attribute__((cleanup(done))) int x = 0; } return SIZE() + seen; } }
int main() { return legacy::f(); }
";
    for standard in ["c++17", "c++20", "c++23"] {
        for (mode, policy) in [("engine", ""), ("policy", "stay legacy::f\n")] {
            let options = &["--judged-control"];
            let tag = format!("wp636-cleanup-{mode}-{standard}");
            // This builds both with Clang and compares what they return.
            let run =
                migrate_at(standard, &tag, main, &[("dep/dep.h", dep)], policy, options, None);
            assert_eq!(run.side("movers").len(), 1, "{mode}: {:?}", run.summary);
            assert!(run.patch.contains("cleanup(::acme::done)"), "{mode}: {}", run.patch);
            let src = run.root.join("src");
            let image = write_image(&run.root, get_str(&run.summary, "overlay").unwrap());
            for (dir, builds) in [(&src, true), (&image, false)] {
                for mut gcc in gccs() {
                    gcc.args([&format!("-std={standard}"), "-w", "-fsyntax-only", "-I"]).arg(&src);
                    let out = gcc.arg(dir.join("m.cpp")).output().unwrap();
                    let said = String::from_utf8_lossy(&out.stderr);
                    assert_eq!(out.status.success(), builds, "{gcc:?}: {said}");
                    let error = "cleanup argument not an identifier";
                    assert_eq!(said.contains(error), !builds, "{gcc:?}: {said}");
                }
            }
        }
    }
}
