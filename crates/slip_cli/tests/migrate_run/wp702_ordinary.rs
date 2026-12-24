//! WP-702 (`spec/landed/migrate/WP-702.md`). A macro of a read-only header names
//! a function by an ordinary lookup, and its caller stays while the function
//! moves. Nobody can write another name in the macro, so the function stays.
//! The other functions of its name move, and a call of one of them must not
//! find the wrong half. Every run is one in a closed world.
use super::wp702_apart::{Program, check};

/// What stays, in the order of the plans, how many units move, and the value.
/// The caller `f` stays by the policy.
struct Case {
    program: Program<'static>,
    stays: &'static [&'static str],
    movers: u64,
    value: i32,
}

const CASES: [Case; 14] = [
    // The caller `g` of both overloads sees one half only, and the other fits too.
    // `pick(long)`, which no lookup at the place finds, moves.
    Case {
        program: Program {
            name: "ordinary-split-owned",
            policy: "stay legacy::f()\n",
            main: r#"#include "t.h"
int main() { return legacy::f() + legacy::g(); }
"#,
            files: &[
                (
                    "dep/dep.h",
                    "#pragma once
#define PICK() pick(0)
",
                ),
                (
                    "t.h",
                    r#"#pragma once
#include "dep/dep.h"
namespace legacy {
inline int pick(int) { return 5; }
inline int pick(long) { return 2; }
inline int f() { return PICK(); }
inline int g() { return pick(0) * 10 + pick(0L); }
}
"#,
                ),
                ("b.cpp", BESIDE),
            ],
        },
        stays: &["lookup_apart: legacy::pick(int)"],
        movers: 3,
        value: 57,
    },
    // The same call in a second macro of the header and in another file.
    Case {
        program: Program {
            name: "ordinary-split-macro",
            policy: "stay legacy::f()\n",
            main: r#"#include "t.h"
int g();
int main() { return legacy::f() + g(); }
"#,
            files: &[
                (
                    "dep/dep.h",
                    "#pragma once
#define PICK() pick(0)
#define PICK2() pick(0)
#define PICKL() pick(0L)
",
                ),
                (
                    "n.cpp",
                    r#"#include "t.h"
namespace legacy { int h() { return PICK2() * 10; }
int hl() { return PICKL(); } }
int g() { return legacy::h() + legacy::hl(); }
"#,
                ),
                (
                    "t.h",
                    r#"#pragma once
#include "dep/dep.h"
namespace legacy {
inline int pick(int) { return 5; }
inline int pick(long) { return 2; }
inline int f() { return PICK(); }
}
"#,
                ),
                ("b.cpp", BESIDE),
            ],
        },
        stays: &["lookup_apart: legacy::pick(int)", "lookup_apart: legacy::h()"],
        movers: 3,
        value: 57,
    },
    // What stays has a parameter and default arguments that move.
    Case {
        program: Program {
            name: "ordinary-default-arg",
            policy: "stay legacy::f()\n",
            main: r#"#include "t.h"
int main() { return legacy::f() + legacy::g(); }
"#,
            files: &[
                (
                    "dep/dep.h",
                    "#pragma once
namespace legacy { inline int pick(long) { return 1; } }
#define PICK() pick(0)
",
                ),
                (
                    "t.h",
                    r#"#pragma once
#include "dep/dep.h"
namespace legacy {
struct N { int v; };
inline int four() { return 4; }
inline int pick(int, N n = N{1}, int m = four()) { return n.v + m; }
inline int f() { return PICK(); }
inline int g() { return pick(0) * 10 + pick(0, N{2}, 1); }
}
"#,
                ),
                ("b.cpp", BESIDE),
            ],
        },
        stays: &["lookup_apart: legacy::pick(int, legacy::N, int)"],
        movers: 4,
        value: 58,
    },
    // The class of the parameter brings the function in at a second call, so it
    // stays after it.
    Case {
        program: Program {
            name: "ordinary-moved-param",
            policy: "stay legacy::f()\n",
            main: r#"#include "t.h"
int main() { return legacy::f() + legacy::g(); }
"#,
            files: &[
                (
                    "dep/dep.h",
                    "#pragma once
namespace legacy { inline int pick(...) { return 1; } }
#define PICK() pick(z)
",
                ),
                (
                    "t.h",
                    r#"#pragma once
#include "dep/dep.h"
namespace legacy {
struct N { int v; N(int x) : v(x) {} };
inline int pick(const N &n) { return n.v + 5; }
inline int f() { int z = 0; return PICK(); }
inline int g() { N z(2); return PICK() * 10; }
}
"#,
                ),
                ("b.cpp", BESIDE),
            ],
        },
        stays: &["lookup_apart: legacy::pick(const legacy::N &)", "lookup_apart: legacy::N"],
        movers: 2,
        value: 75,
    },
    // A template and its specializations stay together.
    Case {
        program: Program {
            name: "ordinary-spec",
            policy: "stay legacy::f()\n",
            main: r#"#include "t.h"
int main() { return legacy::f() + legacy::g(); }
"#,
            files: &[
                (
                    "dep/dep.h",
                    "#pragma once
namespace legacy { inline int pick(long) { return 1; } }
#define PICK() pick(0)
",
                ),
                (
                    "t.h",
                    r#"#pragma once
#include "dep/dep.h"
namespace legacy {
struct N { int v; };
template <class T> inline int pick(T) { return 2; }
template <> inline int pick<int>(int) { return 5; }
template <> inline int pick<N>(N n) { return n.v; }
inline int f() { return PICK(); }
inline int g() { return pick(N{4}) * 10 + pick('a'); }
}
"#,
                ),
                ("b.cpp", BESIDE),
            ],
        },
        stays: &["lookup_apart: legacy::pick"],
        movers: 3,
        value: 47,
    },
    // A template of the same name and its specialization move.
    Case {
        program: Program {
            name: "ordinary-overload-and-template",
            policy: "stay legacy::f()\n",
            main: r#"#include "t.h"
int main() { return legacy::f() + legacy::g(); }
"#,
            files: &[
                (
                    "dep/dep.h",
                    "#pragma once
namespace legacy { inline int pick(long) { return 1; } }
#define PICK() pick(0)
",
                ),
                (
                    "t.h",
                    r#"#pragma once
#include "dep/dep.h"
namespace legacy {
struct N { int v; };
inline int pick(int) { return 5; }
template <class T> inline int pick(T) { return 2; }
template <> inline int pick<N>(N n) { return n.v; }
inline int f() { return PICK(); }
inline int g() { return pick(N{4}) * 10 + pick('a'); }
}
"#,
                ),
                ("b.cpp", BESIDE),
            ],
        },
        stays: &["lookup_apart: legacy::pick(int)"],
        movers: 5,
        value: 47,
    },
    // A using-declaration of the name, in a namespace that moves.
    Case {
        program: Program {
            name: "ordinary-using-inner",
            policy: "stay legacy::f()\n",
            main: r#"#include "t.h"
int main() { return legacy::f() + legacy::sub::h() * 10 + legacy::sub::hl(); }
"#,
            files: &[
                (
                    "dep/dep.h",
                    "#pragma once
namespace legacy { inline int pick(long) { return 1; } }
#define PICK() pick(0)
",
                ),
                (
                    "t.h",
                    r#"#pragma once
#include "dep/dep.h"
namespace legacy {
inline int pick(int) { return 5; }
namespace sub { using legacy::pick; inline int h() { return pick(0); } inline int hl() { return pick(0L); } }
inline int f() { return PICK(); }
}
"#,
                ),
                ("b.cpp", BESIDE),
            ],
        },
        stays: &["lookup_apart: legacy::pick(int)"],
        movers: 4,
        value: 56,
    },
    // Two names at one place find two functions, and both stay in one plan.
    Case {
        program: Program {
            name: "ordinary-two-at-one",
            policy: "stay legacy::f()\n",
            main: r#"#include "t.h"
int main() { return legacy::f(); }
"#,
            files: &[
                (
                    "dep/dep.h",
                    "#pragma once
namespace legacy { inline int pick(long) { return 1; } }
#define PICK() pick(0)
namespace legacy { inline int take(long) { return 2; } }
#define BOTH() (pick(0) * 10 + take(0))
",
                ),
                (
                    "t.h",
                    r#"#pragma once
#include "dep/dep.h"
namespace legacy {
inline int pick(int) { return 5; }
inline int take(int) { return 3; }
inline int f() { return BOTH(); }
}
"#,
                ),
                ("b.cpp", BESIDE),
            ],
        },
        stays: &["lookup_apart: legacy::pick(int); lookup_apart: legacy::take(int)"],
        movers: 1,
        value: 53,
    },
    // What stays has such a call itself.
    Case {
        program: Program {
            name: "ordinary-chain",
            policy: "stay legacy::f()\n",
            main: r#"#include "t.h"
int main() { return legacy::f(); }
"#,
            files: &[
                (
                    "dep/dep.h",
                    "#pragma once
namespace legacy { inline int pick(long) { return 1; } }
#define PICK() pick(0)
namespace legacy { inline int deep(long) { return 2; } }
#define DEEP() deep(0)
",
                ),
                (
                    "t.h",
                    r#"#pragma once
#include "dep/dep.h"
namespace legacy {
inline int deep(int) { return 5; }
inline int pick(int) { return DEEP(); }
inline int f() { return PICK(); }
}
"#,
                ),
                ("b.cpp", BESIDE),
            ],
        },
        stays: &["lookup_apart: legacy::pick(int)", "lookup_apart: legacy::deep(int)"],
        movers: 1,
        value: 5,
    },
    // What stays reads another constant then: 2 and not 5. That image is refused,
    // and the stay of the whole file from WP-636 takes over and is published.
    Case {
        program: Program {
            name: "ordinary-file-takes-over",
            policy: "stay legacy::f()\n",
            main: r#"#include "dep/dep.h"
namespace legacy {
constexpr int k = 5;
inline int pick(int) { return COUNT(); }
inline int f() { return PICK(); }
}
int main() { return legacy::f(); }
"#,
            files: &[
                (
                    "dep/dep.h",
                    "#pragma once
constexpr int k = 2;
namespace legacy { inline int pick(long) { return 1; } }
#define PICK() pick(0)
#define COUNT() k
",
                ),
                ("b.cpp", BESIDE),
            ],
        },
        stays: &["lookup_apart: legacy::pick(int)", "finding: Changed: all of m.cpp: legacy::k"],
        movers: 1,
        value: 5,
    },
    // The same split as in `ordinary-split-owned`. The caller of the other half has
    // arguments that need a promotion.
    Case {
        program: Program {
            name: "ordinary-split-char",
            policy: "stay legacy::f()\n",
            main: r#"#include "t.h"
namespace legacy { int g() { return pick('a') * 10 + pick(0.0f); } }
int main() { return legacy::f() + legacy::g(); }
"#,
            files: &[
                (
                    "dep/dep.h",
                    "#pragma once
#define PICK() pick(0)
",
                ),
                (
                    "t.h",
                    r#"#pragma once
#include "dep/dep.h"
namespace legacy {
inline int pick(int) { return 5; }
inline int pick(long) { return 2; }
inline int pick(double) { return 3; }
inline int f() { return PICK(); }
}
"#,
                ),
                ("b.cpp", BESIDE),
            ],
        },
        stays: &["lookup_apart: legacy::pick(int)"],
        movers: 4,
        value: 58,
    },
    // Like `ordinary-using-inner`, but the caller that stays finds the function by
    // the using-declaration. That stays, and the function moves.
    Case {
        program: Program {
            name: "ordinary-using-found",
            policy: "stay legacy::f()\n",
            main: r#"#include "t.h"
int main() { return legacy::f() + legacy::g() * 10; }
"#,
            files: &[
                (
                    "dep/dep.h",
                    "#pragma once
namespace legacy { inline int pick(double) { return 1; } }
#define PICK() pick(0)
",
                ),
                (
                    "t.h",
                    r#"#pragma once
#include "dep/dep.h"
namespace legacy {
namespace in { inline int pick(int) { return 5; } }
using in::pick;
inline int f() { return PICK(); }
inline int g() { return pick(0); }
}
"#,
                ),
                ("b.cpp", BESIDE),
            ],
        },
        stays: &["lookup_apart: legacy::pick"],
        movers: 3,
        value: 55,
    },
    // Ends with the whole file like `ordinary-file-takes-over`, and at once: the
    // class and its function move together, so no lookup is broken. The call takes
    // a better overload of the destination.
    Case {
        program: Program {
            name: "ordinary-dest-better-ordinary",
            policy: "stay legacy::f()\n",
            main: r#"#include "dep/dep.h"
namespace legacy { struct Base { int v; }; struct S; }
namespace acme { inline int pick(const legacy::S &) { return 1; } }
namespace legacy {
struct S : Base {};
inline int pick(const Base &) { return 5; }
inline int f() { return PICKS(S{}); }
}
int main() { return legacy::f(); }
"#,
            files: &[
                (
                    "dep/dep.h",
                    "#pragma once
#define PICKS(X) pick(X)
",
                ),
                ("b.cpp", BESIDE),
            ],
        },
        stays: &[
            "finding: Changed: all of m.cpp: legacy::Base; legacy::S; legacy::pick(const legacy::Base &)",
        ],
        movers: 1,
        value: 5,
    },
    // Like `ordinary-moved-param`, but the call finds the function by its argument,
    // and both move. The first image is right, and nothing else stays.
    Case {
        program: Program {
            name: "ordinary-better-by-type",
            policy: "stay legacy::f()\n",
            main: r#"#include "t.h"
int main() { return legacy::f() + legacy::g() * 10; }
"#,
            files: &[
                (
                    "dep/dep.h",
                    "#pragma once
#define PICKS(X) pick(X)
",
                ),
                (
                    "t.h",
                    r#"#pragma once
#include "dep/dep.h"
namespace own { struct K { int v; }; inline int pick(const K &) { return 3; } }
namespace legacy {
struct S { int v; operator own::K() const { return own::K{v}; } };
inline int pick(const S &s) { return s.v; }
inline int pick(const own::K &, int = 0) { return 9; }
inline int f() { return PICKS(S{5}); }
inline int g() { return PICKS(S{4}); }
}
"#,
                ),
                ("b.cpp", BESIDE),
            ],
        },
        stays: &[],
        movers: 5,
        value: 45,
    },
];

/// It is independent of all the others, and always moves.
const BESIDE: &str = "namespace legacy { int unrelated() { return 0; } }\n";

#[test]
fn wp702_a_function_that_a_read_only_macro_names_stays_and_its_overloads_move() {
    for Case { program, stays, movers, value } in &CASES {
        check(program, stays, *movers, *value);
    }
}
