//! WP-636. One unit cannot move: a macro names it as the qualifier of its
//! definition, or it names what a read-only file adds to a namespace. The run
//! published nothing. Now that unit stays, and all others move, in the same
//! file, in the files that share a header with it, and in those that use it.
use super::wp571_split::migrate_at;
use super::wp636_stays::{same_value, stays};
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
    /// The unit that a judgment makes stay.
    stays: &'static str,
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
        stays: "legacy::f()",
        movers: 2,
    },
    Program {
        name: "apart",
        main: "#include \"k.h\"\nnamespace legacy { int z() { return 0; } }
int main() { return 3 + legacy::k() + legacy::z(); }\n",
        extra: &[("k.h", K), ("a.cpp", F)],
        value: 7,
        stays: "legacy::f()",
        movers: 3,
    },
    Program {
        name: "used-by-another",
        main: "#include \"k.h\"\nnamespace legacy { int f(); int z() { return 0; } }
int main() { return legacy::f() + legacy::k() + legacy::z(); }\n",
        extra: &[("k.h", K), ("a.cpp", F)],
        value: 7,
        stays: "legacy::f()",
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
        stays: "legacy::f()",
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
        stays: "legacy::S",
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
        stays: "legacy::u()",
        movers: 1,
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
        stays: "legacy::u()",
        movers: 1,
    },
];

const EXT: &str = "#pragma once
namespace acme { namespace ext { inline int z() { return 9; } } }\n";

/// At C++17, C++20 and C++23, linked by Clang and GCC before and after.
#[test]
fn wp636_one_unit_stays_and_the_other_files_move() {
    for standard in ["c++17", "c++20", "c++23"] {
        for p in PROGRAMS {
            let tag = format!("programs-{}", p.name);
            let run = migrate_at(standard, &tag, p.main, p.extra, "", &["--judged-control"], None);
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            let stayed = stays(&run.summary);
            let [(units, ..)] = &stayed[..] else { panic!("{tag}: {stayed:?}") };
            assert_eq!(*units, [p.stays], "{tag}");
            assert_eq!(run.side("movers").len(), p.movers, "{tag}");
            same_value(standard, &run.root, &run.summary, p.value);
        }
    }
}
