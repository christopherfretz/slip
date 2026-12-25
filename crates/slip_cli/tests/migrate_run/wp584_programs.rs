//! WP-584. Programs whose wrong images build, or fail only at the link. The
//! judged control publishes an image that keeps the program's value, or none.
use super::wp463_ladders::{report, rows};
use super::wp571_split::{Run, migrate_within};
use super::wp584_control::migrate;
use super::wp636_stays::{
    Then, answered, causes, first_answer, moved, parts, rejection, same_value, stays,
};
use super::*;

/// How the first search ends. `migrate` links and runs the program before the
/// run and from the published image, and both must return the same value.
enum End {
    Published,
    /// Nothing is published, and only verify's answer stands in the way: it
    /// cannot decide. A row that changed is a `finding` (WP-609).
    Unverified,
    /// Nothing is published, and a reader's row has this reason.
    Row(&'static str),
    /// Nothing is published, and the readers have exactly these rows, which
    /// are findings.
    RowsFor(&'static [&'static str]),
}
use End::{Published, Row, RowsFor, Unverified};

struct Case {
    name: &'static str,
    main: &'static str,
    extra: &'static [(&'static str, &'static str)],
    policy: &'static str,
    first: End,
    /// What stays after that, and how the run ends then (WP-636).
    then: Then<'static>,
}

fn check(family: &str, cases: &[Case]) {
    for Case { name, main, extra, policy, first, then } in cases {
        let run = |rounds, mark: &str| {
            let tag = format!("wp584-{family}-{name}-{mark}");
            let run =
                migrate_within(rounds, &tag, main, extra, policy, &["--judged-control"], None);
            if (*name, mark) == ("other-file-moves", "stays") {
                assert_eq!(moved(&run.summary), 1, "{tag}");
            }
            run
        };
        let tag = format!("{family}-{name}");
        if !then.stays.is_empty() {
            let run = first_answer("c++23", then, parts, run);
            ends(&tag, &run, "budget_exhausted", first);
            continue;
        }
        let run = run(5, "only");
        assert!(causes(&run.root, &run.summary).is_empty(), "{tag}: {:?}", run.summary);
        same_value("c++23", &run.root, &run.summary, then.value);
        ends(&tag, &run, then.stop, first);
    }
}

fn ends(tag: &str, run: &Run, stop: &str, end: &End) {
    let c = report(&run.summary).get("judged_control").unwrap();
    assert_eq!(get_u64(&run.summary, "pins_added"), Some(0), "{tag}");
    assert!(rows(&run.summary, "frozen_observers").is_empty(), "{tag}");
    let alone = !rows(c, "stopped_by_verify_alone").is_empty();
    if let Published = end {
        assert_eq!(run.stop(), "refusal_free", "{tag}: {c:?}");
        assert!(!run.patch.is_empty() && !alone, "{tag}: {c:?}");
        return;
    }
    assert_eq!(run.stop(), stop, "{tag}: {c:?}");
    assert!(run.patch.is_empty(), "{tag}: {}", run.patch);
    let readers = rows(c.get("unpublished").unwrap(), "readers");
    let reasons: Vec<_> = readers
        .iter()
        .flat_map(|reader| rows(reader, "rows"))
        .map(|row| get_str(row, "reason").unwrap())
        .collect();
    let expected = match end {
        Row(reason) => reason,
        RowsFor(_) => "finding",
        Published | Unverified => "unverified",
    };
    assert!(reasons.contains(&expected), "{tag}: {reasons:?}");
    assert_eq!(alone, matches!(end, Unverified), "{tag}: {reasons:?}");
    if let RowsFor(rows) = end {
        assert_eq!(rejection(c.get("unpublished").unwrap()), *rows, "{tag}");
    }
}

const LOOKUP: &[Case] = &[
    Case {
        name: "requires",
        main: "namespace legacy { struct A {}; int f(void*); }
namespace legacy { template <class T> int call(T x) { if constexpr (requires { f(x); }) return 9; else return 4; } }
namespace legacy { inline int f(A) { return 1; } }
int main() { return legacy::call(legacy::A{}); }",
        extra: &[],
        policy: "stay legacy::call
stay legacy::f(legacy::A)",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: legacy::A; legacy::f(void *)"],
            value: 9,
        },
    },
    Case {
        name: "requires-equal-answers",
        main: "namespace legacy { struct A {}; int f(void*); }
namespace legacy { template <class T> int call(T x) { if constexpr (requires { f(x); }) return 9; else return 9; } }
namespace legacy { inline int f(A) { return 1; } }
int main() { return legacy::call(legacy::A{}); }",
        extra: &[],
        policy: "stay legacy::call
stay legacy::f(legacy::A)",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: legacy::A; legacy::f(void *)"],
            value: 9,
        },
    },
    Case {
        name: "requires-type-stays",
        main: "namespace legacy { struct A {}; int f(void*); }
namespace legacy { template <class T> int call(T x) { if constexpr (requires { f(x); }) return 9; else return 4; } }
namespace legacy { inline int f(A) { return 1; } }
int main() { return legacy::call(legacy::A{}); }",
        extra: &[],
        policy: "stay legacy::call
stay legacy::A",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: legacy::f(legacy::A); legacy::f(void *)"],
            value: 9,
        },
    },
    Case {
        name: "requires-overload-stays",
        main: "namespace legacy { struct A {}; int f(void*); }
namespace legacy { template <class T> int call(T x) { if constexpr (requires { f(x); }) return 9; else return 4; } }
namespace legacy { inline int f(A) { return 1; } }
int main() { return legacy::call(legacy::A{}); }",
        extra: &[],
        policy: "stay legacy::f(legacy::A)",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &[
                "finding: legacy::call",
                "finding: Changed: all of m.cpp: legacy::A; legacy::f(void *)",
            ],
            value: 9,
        },
    },
    Case {
        name: "requires-all-move",
        main: "namespace legacy { struct A {}; int f(void*); }
namespace legacy { template <class T> int call(T x) { if constexpr (requires { f(x); }) return 9; else return 4; } }
namespace legacy { inline int f(A) { return 1; } }
int main() { return legacy::call(legacy::A{}); }",
        extra: &[],
        policy: "",
        first: Published,
        then: Then {
            stop: "refusal_free",
            stays: &[],
            value: 9,
        },
    },
    Case {
        name: "requires-general-overload-stays",
        main: "namespace legacy { struct A {}; int f(void*); }
namespace legacy { template <class T> int call(T x) { if constexpr (requires { f(x); }) return 9; else return 4; } }
namespace legacy { inline int f(A) { return 1; } }
int main() { return legacy::call(legacy::A{}); }",
        extra: &[],
        policy: "stay legacy::call
stay legacy::f(void*)",
        first: Published,
        then: Then {
            stop: "refusal_free",
            stays: &[],
            value: 9,
        },
    },
    Case {
        name: "concept",
        main: "namespace legacy { struct A {}; int f(void*); }
namespace legacy { template<class T> concept C = requires(T t) { f(t); }; template<class T> int call(T) { return C<T> ? 9 : 4; } }
namespace legacy { inline int f(A) { return 1; } }
int main() { return legacy::call(legacy::A{}); }",
        extra: &[],
        policy: "stay legacy::call
stay legacy::f(legacy::A)",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &[
                "finding: legacy::C",
                "finding: Changed: all of m.cpp: legacy::A; legacy::f(void *)",
            ],
            value: 9,
        },
    },
    Case {
        name: "concept-stays",
        main: "namespace legacy { struct A {}; int f(void*); }
namespace legacy { template<class T> concept C = requires(T t) { f(t); }; template<class T> int call(T) { return C<T> ? 9 : 4; } }
namespace legacy { inline int f(A) { return 1; } }
int main() { return legacy::call(legacy::A{}); }",
        extra: &[],
        policy: "stay legacy::call
stay legacy::f(legacy::A)
stay legacy::C",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: legacy::A; legacy::f(void *)"],
            value: 9,
        },
    },
    Case {
        name: "return-type",
        main: "namespace legacy { struct A {}; int f(void*); }
namespace legacy { template<class T> auto call_(T t,int) -> decltype(f(t),0) { return 9; } template<class T> int call_(T,long) { return 4; } template<class T> int call(T t) { return call_(t,0); } }
namespace legacy { inline int f(A) { return 1; } }
int main() { return legacy::call(legacy::A{}); }",
        extra: &[],
        policy: "stay legacy::call
stay legacy::f(legacy::A)
stay legacy::call_",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: legacy::A; legacy::f(void *)"],
            value: 9,
        },
    },
    Case {
        name: "noexcept",
        main: "namespace legacy { struct A {}; int f(...); }
namespace legacy { template<class T> int call(T x) { return noexcept(f(x)) ? 9 : 4; } }
namespace legacy { inline int f(A) noexcept { return 1; } }
int main() { return legacy::call(legacy::A{}); }",
        extra: &[],
        policy: "stay legacy::call
stay legacy::f(legacy::A)",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: legacy::A; legacy::f(...)"],
            value: 9,
        },
    },
    Case {
        name: "noexcept-type-stays",
        main: "namespace legacy { struct A {}; int f(...); }
namespace legacy { template<class T> int call(T x) { return noexcept(f(x)) ? 9 : 4; } }
namespace legacy { inline int f(A) noexcept { return 1; } }
int main() { return legacy::call(legacy::A{}); }",
        extra: &[],
        policy: "stay legacy::call
stay legacy::A",
        first: Row("diagnostic"),
        then: Then {
            stop: "base_verified",
            stays: &[
                "diagnostic: use of undeclared identifier 'f': \
                 all of m.cpp: legacy::f(...); legacy::f(legacy::A)",
            ],
            value: 9,
        },
    },
    Case {
        name: "sizeof",
        main: "namespace legacy { struct A {}; char f(...); }
namespace legacy { template<class T> int call(T x) { return sizeof(f(x)) + 0; } }
namespace legacy { struct Big { char b[9]; }; Big f(A); }
int main() { return legacy::call(legacy::A{}); }",
        extra: &[],
        policy: "stay legacy::call
stay legacy::A",
        first: Row("diagnostic"),
        then: Then {
            stop: "base_verified",
            stays: &[
                "diagnostic: use of undeclared identifier 'f': \
                 all of m.cpp: legacy::Big; legacy::f(...); legacy::f(legacy::A)",
            ],
            value: 9,
        },
    },
    Case {
        name: "operator",
        main: "namespace legacy { struct A {}; struct B { B(A) {} }; inline int operator+(B,int) { return 4; } }
namespace legacy { template<class T> int call(T x) { return x + 0; } }
namespace legacy { inline int operator+(A,int) { return 9; } }
int main() { return legacy::call(legacy::A{}); }",
        extra: &[],
        policy: "stay legacy::call
stay legacy::A
stay legacy::B
stay legacy::operator+(legacy::B, int)",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &["finding: DerivedChanged: all of m.cpp: legacy::operator+(legacy::A, int)"],
            value: 9,
        },
    },
    Case {
        name: "other-namespace",
        main: "namespace legacy { struct A { int n; }; }
namespace g { template<class T> int swp(T&, T&) { return 4; } template<class T> int call(T a) { return swp(a, a); } }
namespace legacy { inline int swp(A&, A&) { return 9; } }
int main() { return g::call(legacy::A{1}); }",
        extra: &[],
        policy: "stay legacy::A",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &[
                "finding: DerivedChanged: all of m.cpp: legacy::swp(legacy::A &, legacy::A &)",
            ],
            value: 9,
        },
    },
    Case {
        name: "other-namespace-overload-stays",
        main: "namespace legacy { struct A { int n; }; }
namespace g { template<class T> int swp(T&, T&) { return 4; } template<class T> int call(T a) { return swp(a, a); } }
namespace legacy { inline int swp(A&, A&) { return 9; } }
int main() { return g::call(legacy::A{1}); }",
        extra: &[],
        policy: "stay legacy::swp",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &["finding: DerivedChanged: all of m.cpp: legacy::A"],
            value: 9,
        },
    },
    Case {
        name: "other-namespace-requires",
        main: "namespace legacy { struct A { int n; }; }
namespace g { template<class T> int call(T a) { if constexpr (requires { swp(a, a); }) return 9; else return 4; } }
namespace legacy { inline int swp(A&, A&) { return 9; } }
int main() { return g::call(legacy::A{1}); }",
        extra: &[],
        policy: "stay legacy::A",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &[
                "finding: DerivedChanged: all of m.cpp: legacy::swp(legacy::A &, legacy::A &)",
            ],
            value: 9,
        },
    },
    Case {
        name: "other-namespace-requires-overload-stays",
        main: "namespace legacy { struct A { int n; }; }
namespace g { template<class T> int call(T a) { if constexpr (requires { swp(a, a); }) return 9; else return 4; } }
namespace legacy { inline int swp(A&, A&) { return 9; } }
int main() { return g::call(legacy::A{1}); }",
        extra: &[],
        policy: "stay legacy::swp",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &["finding: DerivedChanged: all of m.cpp: legacy::A"],
            value: 9,
        },
    },
    Case {
        name: "template-in-header",
        main: r#"#include "h.h"
namespace legacy { inline int swp(A&, A&) { return 9; } }
int k();
int main() { return g::call(legacy::A{1}) + k(); }"#,
        extra: &[("h.h", "#pragma once
namespace legacy { struct A { int n; }; }
namespace g { template<class T> int call(T a) { if constexpr (requires { swp(a, a); }) return 9; else return 4; } }"), ("k.cpp", "namespace legacy { int z() { return 0; } }
int k() { return legacy::z(); }")],
        policy: "stay legacy::swp",
        first: RowsFor(&["m.cpp: finding: DerivedChanged x2"]),
        then: Then {
            stop: "refusal_free",
            stays: &["adl_reach_lost: legacy::A"],
            value: 9,
        },
    },
    Case {
        name: "template-in-read-only-header",
        main: r#"#include "dep/h.h"
namespace legacy { struct A { int n; }; inline int swp(A&, A&) { return 9; } }
int main() { return g::call(legacy::A{1}); }"#,
        extra: &[("dep/h.h", "#pragma once
namespace g { template<class T> int call(T a) { if constexpr (requires { swp(a, a); }) return 9; else return 4; } }")],
        policy: "stay legacy::swp",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &["adl_reach_lost: legacy::A"],
            value: 9,
        },
    },
    Case {
        name: "range-for",
        main: "namespace legacy { struct A { int x=4; const int* begin() const { return &x; } const int* end() const { return &x+1; } }; }
namespace legacy { template<class T> int call(T t) { int s=0; for (int i : t) s+=i; return s; } }
int main() { return legacy::call(legacy::A{}); }",
        extra: &[],
        policy: "stay legacy::call",
        first: Published,
        then: Then {
            stop: "refusal_free",
            stays: &[],
            value: 4,
        },
    },
];

/// A kept template calls or tests `f` with a type whose namespace finds more
/// overloads than the template sees by itself. An image that moves the type
/// or the later overload alone changes the answer.
///
/// `swp` stays in the two programs whose template is in a header, and it is
/// found through `A`. So `A` stays for that (`adl_reach_lost`). The first one
/// publishes the independent file, and the value is 9 before and after. The
/// second has no other mover.
#[test]
fn wp584_a_lookup_that_changes_with_the_move_is_not_published() {
    check("lookup", LOOKUP);
}

const SETS: &[Case] = &[
    Case {
        name: "default-argument",
        main: r#"#include "dep/dep.h"
namespace legacy { extern "C" int cf(int x, int y) { return x + y; } }
// apart
namespace app { template <class T> int f(T t) { if constexpr (requires { legacy::cf(t); }) return 3; else return 4; } }
int main() { return app::f(1); }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }"#,
        extra: &[(
            "dep/dep.h",
            r#"#pragma once
namespace acme { extern "C" int cf(int, int = 3); }"#,
        )],
        policy: "",
        first: Row("finding"),
        then: Then {
            stop: "rejected",
            stays: &["finding: DerivedChanged: all of m.cpp: legacy::unrelated()"],
            value: 4,
        },
    },
    Case {
        name: "default-argument-noexcept",
        main: r#"#include "dep/dep.h"
namespace legacy { extern "C" int cf(int x, int y) noexcept(true) { return x + y; } }
// apart
namespace app { template <class T> int f(T t) { if constexpr (requires { legacy::cf(t); }) return 3; else return 4; } }
int main() { return app::f(1); }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }"#,
        extra: &[(
            "dep/dep.h",
            r#"#pragma once
namespace acme { extern "C" int cf(int, int = 3) noexcept(true); }"#,
        )],
        policy: "",
        first: Row("finding"),
        then: Then {
            stop: "rejected",
            stays: &["finding: DerivedChanged: all of m.cpp: legacy::unrelated()"],
            value: 4,
        },
    },
    Case {
        name: "default-argument-two-files",
        main: r#"#include "h.h"
#include "dep/dep.h"
namespace app { template <class T> int f(T t) { if constexpr (requires { legacy::cf(t); }) return 3; else return 4; } }
int main() { return app::f(1); }"#,
        extra: &[
            (
                "dep/dep.h",
                r#"#pragma once
namespace acme { extern "C" int cf(int, int = 3); }"#,
            ),
            (
                "h.h",
                r#"#pragma once
namespace legacy { extern "C" int cf(int, int); }"#,
            ),
            (
                "d.cpp",
                r#"#include "h.h"
namespace legacy { extern "C" int cf(int x, int y) { return x + y; } int z() { return 0; } }"#,
            ),
        ],
        policy: "",
        first: RowsFor(&["m.cpp: finding: DerivedChanged"]),
        then: Then {
            stop: "refusal_free",
            stays: &["finding: DerivedChanged: all that m.cpp reads: legacy::cf(int, int)"],
            value: 4,
        },
    },
    Case {
        name: "overload-stays",
        main: r#"#include "dep/dep.h"
namespace other { inline int h(double) { return 2; } }
namespace legacy { inline int h(int) { return 1; } using other::h; }
// apart
template <class T> int call(T (*)(T), long) { return 7; }
int call(int (*)(int), int) { return 8; }
int main() { return call(legacy::h, 1L); }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }"#,
        extra: &[(
            "dep/dep.h",
            "#pragma once
namespace legacy { inline long h(long) { return 7; } }",
        )],
        policy: "",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &[
                "finding: Changed: all of m.cpp: legacy::h; legacy::h(int); legacy::unrelated()",
            ],
            value: 8,
        },
    },
    Case {
        name: "overload-stays-two-files",
        main: r#"#include "dep/dep.h"
namespace other { inline int h(double) { return 2; } }
namespace legacy { inline int h(int) { return 1; } using other::h; }
// apart
template <class T> int call(T (*)(T), long) { return 7; }
int call(int (*)(int), int) { return 8; }
int main() { return call(legacy::h, 1L); }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }"#,
        extra: &[
            (
                "dep/dep.h",
                "#pragma once
namespace legacy { inline long h(long) { return 7; } }",
            ),
            ("k.cpp", "namespace legacy { int k() { return 0; } }"),
        ],
        policy: "",
        first: Row("finding"),
        then: Then {
            stop: "refusal_free",
            stays: &[
                "finding: Changed: all of m.cpp: legacy::h; legacy::h(int); legacy::unrelated()",
            ],
            value: 8,
        },
    },
    Case {
        name: "overload-stays-unqualified",
        main: r#"#include "dep/dep.h"
namespace legacy { inline int h(int) { return 1; } }
namespace legacy { template <class T> int call(T (*)(T), long) { return 7; }
int call(int (*)(int), int) { return 8; }
int go() { return call(h, 1L); } }
int main() { return legacy::go(); }"#,
        extra: &[(
            "dep/dep.h",
            "#pragma once
namespace legacy { inline long h(long) { return 7; } }",
        )],
        policy: "",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &[
                "finding: legacy::go()",
                "finding: Changed: \
all of m.cpp: legacy::call; legacy::call(int (*)(int), int); legacy::h(int)",
            ],
            value: 8,
        },
    },
    Case {
        name: "no-read-only-overload-used",
        main: r#"#include "dep/dep.h"
namespace legacy { inline int h(int) { return 1; } }
template<class T> auto pick(T* p) { return 7; }
int pick(int(*)(int)) { return 8; }
int main() { return pick(legacy::h) ; }"#,
        extra: &[(
            "dep/dep.h",
            "#pragma once
namespace legacy { inline long h(long) { return 7; } }",
        )],
        policy: "",
        first: Published,
        then: Then { stop: "refusal_free", stays: &[], value: 8 },
    },
];

/// The found set of a kept name differs between the two namespaces: by a
/// default argument, or because a read-only overload stays.
#[test]
fn wp584_a_found_set_that_changes_with_the_move_is_not_published() {
    check("sets", SETS);
}

const LOCAL: &[Case] = &[
    Case {
        name: "function",
        main: "#define OPEN namespace legacy
#define BOTH(N) OPEN { namespace { int f(); } } namespace N { namespace { int f() { return 3; } } }
BOTH(legacy)
namespace legacy { int go() { return f(); } }
int g();
int main() { return legacy::go() - 2 - g(); }",
        extra: &[("b.cpp", "#define T(N) namespace N { namespace { int f() { return 1; } } }
T(legacy)
int g() { return legacy::f(); }")],
        policy: "",
        first: Unverified,
        then: Then {
            stop: "base_verified",
            stays: &[
                "unverified: Indeterminate: \
                 all of m.cpp: legacy::(anonymous namespace)::f(); legacy::go()",
            ],
            value: 0,
        },
    },
    Case {
        name: "through-a-header",
        main: r#"#include "h.h"
BOTH(legacy)
namespace legacy { int go() { return f(); } }
int g();
int main() { return legacy::go() - 3 - g(); }"#,
        extra: &[("h.h", "#pragma once
#define OPEN namespace legacy
#define BOTH(N) OPEN { namespace { int f(); } } namespace N { namespace { int f() { return 3; } } }"), ("b.cpp", r#"#include "h.h"
#define T(N) namespace N { namespace { int f() { return 0; } } }
T(legacy)
int g() { return legacy::f(); }"#)],
        policy: "",
        first: Unverified,
        then: Then {
            stop: "base_verified",
            stays: &[
                "unverified: Indeterminate: \
                 all of m.cpp: legacy::(anonymous namespace)::f(); legacy::go()",
            ],
            value: 0,
        },
    },
    Case {
        name: "static-function",
        main: "#define OPEN namespace legacy
#define BOTH(N) OPEN { static int f(); } namespace N { static int f() { return 3; } }
BOTH(legacy)
namespace legacy { int go() { return f(); } }
int g();
int main() { return legacy::go() - 2 - g(); }",
        extra: &[("b.cpp", "#define T(N) namespace N { static int f() { return 1; } }
T(legacy)
int g() { return legacy::f(); }")],
        policy: "",
        first: Unverified,
        then: Then {
            stop: "base_verified",
            stays: &[
                "spelling: legacy::go()",
                "unverified: Indeterminate: all of m.cpp: legacy::f()",
            ],
            value: 0,
        },
    },
    Case {
        name: "function-template",
        main: "#define OPEN namespace legacy
#define BOTH(N) OPEN { namespace { template<class T> int f(T); } } namespace N { namespace { template<class T> int f(T) { return 3; } } }
BOTH(legacy)
namespace legacy { int go() { return f(1); } }
int g();
int main() { return legacy::go() - 2 - g(); }",
        extra: &[("b.cpp", "#define T(N) namespace N { namespace { template<class T> int f(T) { return 1; } } }
T(legacy)
int g() { return legacy::f(1); }")],
        policy: "",
        first: Unverified,
        then: Then {
            stop: "base_verified",
            stays: &[
                "unverified: Indeterminate: \
                 all of m.cpp: legacy::(anonymous namespace)::f; legacy::go()",
            ],
            value: 0,
        },
    },
    Case {
        name: "variable",
        main: "#define OPEN namespace legacy
#define BOTH(N) OPEN { namespace { extern int v; } } namespace N { namespace { int v = 3; } }
BOTH(legacy)
namespace legacy { int go() { return v; } }
int g();
int main() { return legacy::go() - 2 - g(); }",
        extra: &[("b.cpp", "#define T(N) namespace N { namespace { int v = 1; } }
T(legacy)
int g() { return legacy::v; }")],
        policy: "",
        first: Unverified,
        then: Then {
            stop: "base_verified",
            stays: &[
                "unverified: Indeterminate: \
                 all of m.cpp: legacy::(anonymous namespace)::v; legacy::go()",
            ],
            value: 0,
        },
    },
    Case {
        name: "three-files",
        main: "#define OPEN namespace legacy
#define BOTH(N) OPEN { namespace { int f(); } } namespace N { namespace { int f() { return 3; } } }
BOTH(legacy)
namespace legacy { int go() { return f(); } }
int g(); int h();
int main() { return legacy::go() - 2 - g() - h(); }",
        extra: &[("b.cpp", "#define T(N) namespace N { namespace { int f() { return 1; } } }
T(legacy)
int g() { return legacy::f(); }"), ("c.cpp", "namespace legacy { namespace { int f() { return 0; } } }
int h() { return legacy::f(); }")],
        policy: "",
        first: Unverified,
        then: Then {
            stop: "refusal_free",
            stays: &[
                "unverified: Indeterminate: \
                 all of m.cpp: legacy::(anonymous namespace)::f(); legacy::go()",
            ],
            value: 0,
        },
    },
    Case {
        name: "class",
        main: "#define OPEN namespace legacy
#define BOTH(N) OPEN { namespace { struct S; } } namespace N { namespace { struct S { int n = 3; }; } }
BOTH(legacy)
namespace legacy { int go() { return S{}.n; } }
int g();
int main() { return legacy::go() - 2 - g(); }",
        extra: &[("b.cpp", "#define T(N) namespace N { namespace { struct S { int n = 1; }; } }
T(legacy)
int g() { return legacy::S{}.n; }")],
        policy: "",
        first: Row("diagnostic"),
        then: Then {
            stop: "base_verified",
            stays: &[
                "refused_name: legacy::go()",
                "unverified: Indeterminate: all of m.cpp: legacy::(anonymous namespace)::S",
            ],
            value: 0,
        },
    },
    Case {
        name: "no-other-file",
        main: "#define OPEN namespace legacy
#define BOTH(N) OPEN { namespace { int f(); } } namespace N { namespace { int f() { return 3; } } }
BOTH(legacy)
namespace legacy { int go() { return f(); } }
int g();
int main() { return legacy::go() - 3 ; }",
        extra: &[],
        policy: "",
        first: Row("split"),
        then: Then {
            stop: "base_verified",
            stays: &[
                "split: legacy::(anonymous namespace)::f()",
                "refused_name: legacy::go()",
            ],
            value: 0,
        },
    },
    Case {
        name: "other-name",
        main: "#define OPEN namespace legacy
#define BOTH(N) OPEN { namespace { int f(); } } namespace N { namespace { int f() { return 3; } } }
BOTH(legacy)
namespace legacy { int go() { return f(); } }
int g();
int main() { return legacy::go() - 2 - g(); }",
        extra: &[("b.cpp", "#define T(N) namespace N { namespace { int f2() { return 1; } } }
T(legacy)
int g() { return legacy::f2(); }")],
        policy: "",
        first: Row("split"),
        then: Then {
            stop: "base_verified",
            stays: &[
                "split: legacy::(anonymous namespace)::f()",
                "refused_name: legacy::go()",
            ],
            value: 0,
        },
    },
    Case {
        name: "other-file-moves",
        main: "#define OPEN namespace legacy
#define BOTH(N) OPEN { namespace { int f(); } } namespace N { namespace { int f() { return 3; } } }
BOTH(legacy)
namespace legacy { int go() { return f(); } }
int g();
int main() { return legacy::go() - 2 - g(); }",
        extra: &[("b.cpp", "namespace legacy { namespace { int f() { return 1; } } }
int g() { return legacy::f(); }")],
        policy: "",
        first: Row("split"),
        then: Then {
            stop: "refusal_free",
            stays: &[
                "split: legacy::(anonymous namespace)::f()",
                "refused_name: legacy::go()",
            ],
            value: 0,
        },
    },
    Case {
        name: "policy-stayer",
        main: "#define OPEN namespace legacy
#define BOTH(N) OPEN { namespace { int f(); } } namespace N { namespace { int f() { return 3; } } }
BOTH(legacy)
namespace legacy { int go() { return f(); } }
int g();
int main() { return legacy::go() - 2 - g(); }",
        extra: &[("b.cpp", "namespace legacy { namespace { int f() { return 1; } } int keep() { return f(); } }
int g() { return legacy::keep(); }")],
        policy: "stay legacy::keep",
        first: Row("split"),
        then: Then {
            stop: "base_verified",
            stays: &[
                "split: legacy::(anonymous namespace)::f()",
                "refused_name: legacy::(anonymous namespace)::f(); refused_name: legacy::go()",
            ],
            value: 0,
        },
    },
];

/// A macro opens the moving namespace for a declaration, and its argument
/// names the kept one for the definition. The entity is local to its file
/// and another file has a stayer of the same key.
#[test]
fn wp584_a_split_of_a_local_entity_is_not_published() {
    check("local", LOCAL);
}

const SPLIT: &[Case] = &[
    Case {
        name: "same-namespace",
        main: "#define OPEN namespace legacy
namespace legacy { struct N { int n; }; template<class T> int hv(T) { return 9; } template<class T> int look(T t) { return hv(t); } }
#define BOTH(M) OPEN { int hv(N); } namespace M { int hv(N a) { return a.n; } }
BOTH(legacy)
int main() { return legacy::look(legacy::N{3}) - 3; }",
        extra: &[],
        policy: "",
        first: Row("split"),
        then: Then {
            stop: "base_verified",
            stays: &[
                "split: legacy::hv(legacy::N)",
                "finding: legacy::look",
                "finding: Changed: all of m.cpp: legacy::N; legacy::hv",
            ],
            value: 0,
        },
    },
    Case {
        name: "two-files",
        main: "#define OPEN namespace legacy
namespace legacy { struct N { int n; }; template<class T> int hv(T) { return 9; } template<class T> int look(T t) { return hv(t); } }
#define BOTH(M) OPEN { int hv(N); } namespace M { int hv(N a) { return a.n; } }
BOTH(legacy)
int main() { return legacy::look(legacy::N{3}) - 3; }",
        extra: &[("k.cpp", "namespace legacy { int z() { return 0; } }")],
        policy: "",
        first: Row("split"),
        then: Then {
            stop: "refusal_free",
            stays: &[
                "split: legacy::hv(legacy::N)",
                "finding: legacy::look",
                "finding: Changed: all of m.cpp: legacy::N; legacy::hv",
            ],
            value: 0,
        },
    },
    Case {
        name: "global-template",
        main: "#define OPEN namespace legacy
inline int hv(...) { return 9; }
template<class T> int look(T t) { return hv(t); }
namespace legacy { struct N { int n; }; }
#define BOTH(M) OPEN { int hv(N); } namespace M { int hv(N a) { return a.n; } }
BOTH(legacy)
int main() { return look(legacy::N{3}) - 3; }",
        extra: &[],
        policy: "",
        first: Row("split"),
        then: Then {
            stop: "base_verified",
            stays: &[
                "split: legacy::hv(legacy::N)",
                "finding: DerivedChanged: all of m.cpp: legacy::N",
            ],
            value: 0,
        },
    },
    Case {
        name: "requires",
        main: "#define OPEN namespace legacy
template<class T> int look(T t) { if constexpr (requires { hv(t); }) return 3; else return 9; }
namespace legacy { struct N { int n; }; }
#define BOTH(M) OPEN { int hv(N); } namespace M { int hv(N a) { return a.n; } }
BOTH(legacy)
int main() { return look(legacy::N{3}) - 3; }",
        extra: &[],
        policy: "",
        first: Row("split"),
        then: Then {
            stop: "base_verified",
            stays: &[
                "split: legacy::hv(legacy::N)",
                "finding: DerivedChanged: all of m.cpp: legacy::N",
            ],
            value: 0,
        },
    },
    Case {
        name: "function-pointer",
        main: "#define OPEN namespace legacy
namespace legacy { struct N { int n; }; template<class T> int hv(T) { return 9; } template<class T> int look(T t) { int (*p)(T) = &hv; return p(t); } }
#define BOTH(M) OPEN { int hv(N); } namespace M { int hv(N a) { return a.n; } }
BOTH(legacy)
int main() { return legacy::look(legacy::N{3}) - 3; }",
        extra: &[],
        policy: "",
        first: Row("split"),
        then: Then {
            stop: "refusal_free",
            stays: &["split: legacy::hv(legacy::N)"],
            value: 6,
        },
    },
];

/// The declaration that moves is the one a template's call found, and the
/// definition stays. The call falls back to a worse overload.
#[test]
fn wp584_a_split_that_changes_a_templates_call_is_not_published() {
    check("split", SPLIT);
}

const STRINGIZED: &[Case] = &[
    Case {
        name: "same-namespace",
        main: "#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;
namespace legacy { struct N { int n; }; template<class T> int hv(T) { return 9; } template<class T> int look(T t) { return hv(t); } }
WRAP(namespace legacy { int hv(N a) { return a.n; } })
int main() { return legacy::look(legacy::N{3}) - 3; }",
        extra: &[],
        policy: "",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &[
                "finding: legacy::look",
                "finding: Changed: all of m.cpp: legacy::N; legacy::hv",
            ],
            value: 0,
        },
    },
    Case {
        name: "global-template",
        main: "#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;
inline int hv(...) { return 9; }
template<class T> int look(T t) { return hv(t); }
namespace legacy { struct N { int n; }; }
WRAP(namespace legacy { int hv(N a) { return a.n; } })
int main() { return look(legacy::N{3})-3; }",
        extra: &[],
        policy: "",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &["finding: DerivedChanged: all of m.cpp: legacy::N"],
            value: 0,
        },
    },
    Case {
        name: "operator",
        main: "#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;
struct Any { template<class T> Any(T) {} };
inline int operator+(Any, Any) { return 9; }
template<class T> int look(T t) { return t + t; }
namespace legacy { struct N { int n; }; }
WRAP(namespace legacy { int operator+(N a, N) { return a.n; } })
int main() { return look(legacy::N{3})-3; }",
        extra: &[],
        policy: "",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &["finding: DerivedChanged: all of m.cpp: legacy::N"],
            value: 0,
        },
    },
    Case {
        name: "requires",
        main: "#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;
template<class T> int look(T t) { if constexpr (requires { hv(t); }) return 3; else return 9; }
namespace legacy { struct N { int n; }; }
WRAP(namespace legacy { int hv(N a) { return a.n; } })
int main() { return look(legacy::N{3})-3; }",
        extra: &[],
        policy: "",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &["finding: DerivedChanged: all of m.cpp: legacy::N"],
            value: 0,
        },
    },
    Case {
        name: "base-class",
        main: "#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;
inline int hv(...) { return 9; }
template<class T> int look(T t) { return hv(t); }
namespace legacy { struct N { int n; }; }
namespace x { struct D : legacy::N {}; }
WRAP(namespace legacy { int hv(N a) { return a.n; } })
int main() { return look(x::D{{3}})-3; }",
        extra: &[],
        policy: "",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &["finding: DerivedChanged: all of m.cpp: legacy::N"],
            value: 0,
        },
    },
    Case {
        name: "template-argument",
        main: "#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;
inline int hv(...) { return 9; }
template<class T> struct Box { T t; };
template<class T> int look(T t) { return hv(t); }
namespace legacy { struct N { int n; }; }
WRAP(namespace legacy { int hv(Box<N> a) { return a.t.n; } })
int main() { return look(Box<legacy::N>{{3}})-3; }",
        extra: &[],
        policy: "",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &["finding: DerivedChanged: all of m.cpp: legacy::N"],
            value: 0,
        },
    },
    Case {
        name: "two-files",
        main: r#"#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;
#include "h.h"
WRAP(namespace legacy { int hv(N a) { return a.n; } })
int k();
int main() { return look(legacy::N{3})-3 + k(); }"#,
        extra: &[("h.h", "#pragma once
inline int hv(...) { return 9; }
template<class T> int look(T t) { return hv(t); }
namespace legacy { struct N { int n; }; int hv(N); }"), ("k.cpp", r#"#include "h.h"
int k() { return look(legacy::N{0}); }"#)],
        policy: "",
        first: RowsFor(&[
            "k.cpp: finding: DerivedChanged",
            "m.cpp: finding: DerivedChanged",
        ]),
        then: Then {
            stop: "base_verified",
            stays: &["finding: DerivedChanged: all that k.cpp reads; \
                 finding: DerivedChanged: all that m.cpp reads: legacy::N"],
            value: 0,
        },
    },
    Case {
        name: "no-template",
        main: "#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;
inline int hv(...) { return 9; }
namespace legacy { struct N { int n; }; }
WRAP(namespace legacy { int hv(N a) { return a.n; } })
int main() { return hv(legacy::N{3})-3; }",
        extra: &[],
        policy: "",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &["finding: Changed: all of m.cpp: legacy::N"],
            value: 0,
        },
    },
    Case {
        name: "hidden-friend",
        main: "#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;
inline int hv(...) { return 9; }
template<class T> int look(T t) { return hv(t); }
namespace legacy { struct N { int n; friend int hv(N a) { return a.n; } }; }
int main() { return look(legacy::N{3})-3; }",
        extra: &[],
        policy: "",
        first: Published,
        then: Then {
            stop: "refusal_free",
            stays: &[],
            value: 0,
        },
    },
];

/// An overload written in a stringized macro argument stays, and the type
/// that leads a template's call to it moves.
#[test]
fn wp584_a_type_does_not_move_away_from_a_stringized_overload() {
    check("stringized", STRINGIZED);
}

const RIGHT: &[Case] = &[
    Case {
        name: "unused-class",
        main: "#define OPEN namespace legacy
#define BOTH(N) OPEN { namespace { struct S; } } namespace N { namespace { struct S { int n = 3; }; } }
BOTH(legacy)
namespace legacy { int go() { S* p = nullptr; return p ? 1 : 3; } }
int g();
int main() { return legacy::go() - 2 - g(); }",
        extra: &[("b.cpp", "#define T(N) namespace N { namespace { struct S { int n = 1; }; } }
T(legacy)
int g() { return legacy::S{}.n; }")],
        policy: "",
        first: Unverified,
        then: Then {
            stop: "base_verified",
            stays: &[
                "unverified: Indeterminate: \
                 all of m.cpp: legacy::(anonymous namespace)::S; legacy::go()",
            ],
            value: 0,
        },
    },
    Case {
        name: "unused-static-function",
        main: "#define OPEN namespace legacy
#define BOTH(N) OPEN { static int f(); } namespace N { static int f() { return 3; } }
BOTH(legacy)
namespace legacy { int go() { return 3; } }
int g();
int main() { return legacy::go() - 2 - g(); }",
        extra: &[("b.cpp", "#define T(N) namespace N { static int f() { return 1; } }
T(legacy)
int g() { return legacy::f(); }")],
        policy: "",
        first: Unverified,
        then: Then {
            stop: "base_verified",
            stays: &["unverified: Indeterminate: all of m.cpp: legacy::f(); legacy::go()"],
            value: 0,
        },
    },
    Case {
        name: "requires-equal-answers",
        main: "#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;
template<class T> int look(T t) { if constexpr (requires { hv(t); }) return 3; else return 3; }
namespace legacy { struct N { int n; }; }
WRAP(namespace legacy { int hv(N a) { return a.n; } })
int main() { return look(legacy::N{3})-3; }",
        extra: &[],
        policy: "",
        first: Row("finding"),
        then: Then {
            stop: "base_verified",
            stays: &["finding: DerivedChanged: all of m.cpp: legacy::N"],
            value: 0,
        },
    },
];

/// STATED LIMITS, not wanted behaviour. These images would return the same
/// value, and verify does not accept their readers.
#[test]
fn wp584_limit_right_images_that_verify_does_not_accept_are_not_published() {
    check("right", RIGHT);
}

/// How a run over [`DIRECTIVES`] ends.
enum Directive {
    Moves,
    /// The first image is rejected for these rows. Then this stays, and nothing
    /// is published.
    Stays(&'static [&'static str], &'static str),
    /// The edits of the first image have no image, and the summary says why.
    NoImage,
}
use Directive::{Moves, NoImage, Stays};

type Files = &'static [(&'static str, &'static str)];
const FLAT: Files = &[
    (
        "a.h",
        "#pragma once
namespace llvm { namespace sys { int f(); } }",
    ),
    (
        "d.cpp",
        r#"#include "a.h"
namespace llvm { namespace sys { int f() { return 7; } } }"#,
    ),
];
const NESTED: Files = &[
    (
        "a.h",
        "#pragma once
namespace llvm { namespace sys { namespace fs { int f(); } } }",
    ),
    (
        "d.cpp",
        r#"#include "a.h"
namespace llvm { namespace sys { namespace fs { int f() { return 7; } } } }"#,
    ),
];
const BACK: Files = &[
    (
        "a.h",
        "#pragma once
namespace llvm { namespace sys { int f(); namespace z { using namespace llvm; } } }",
    ),
    (
        "d.cpp",
        r#"#include "a.h"
namespace llvm { namespace sys { int f() { return 7; } } }"#,
    ),
];
const AROUND: Files = &[
    (
        "a.h",
        "#pragma once
namespace llvm { namespace sys { int f(); namespace z { } } }
namespace o { using namespace llvm; }
namespace llvm { namespace sys { namespace z { using namespace o; } } }",
    ),
    (
        "d.cpp",
        r#"#include "a.h"
namespace llvm { namespace sys { int f() { return 7; } } }"#,
    ),
];
const MEMBERS: Files = &[("a.h", "#pragma once
namespace llvm { int h(); namespace sys { class P { public: static int a(); static int b(int); }; int f(); } }")];
const DEEP: Files = &[
    (
        "a.h",
        "#pragma once
namespace llvm { namespace sys { namespace fs { int f(); } namespace z { } } }
namespace o { using namespace llvm; }
namespace llvm { namespace sys { namespace z { using namespace o; } } }",
    ),
    (
        "d.cpp",
        r#"#include "a.h"
namespace llvm { namespace sys { namespace fs { int f() { return 7; } } } }"#,
    ),
];

/// The name, the shared files, `m.cpp` after its `#include "a.h"`, its other
/// files, and the end.
const DIRECTIVES: &[(&str, Files, &str, Files, Directive)] = &[
    ("global", FLAT, "using namespace llvm;
using namespace sys;
int g() { return f(); }
int main() { return g(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name", "m.cpp: diagnostic: use of undeclared identifier 'f'", "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+53..56 meets a claim of the plan (fail closed)"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f()")),
    ("qualuse", FLAT, "using namespace llvm;
using namespace sys;
int g() { return sys::f(); }
int main() { return g(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name", "m.cpp: diagnostic: use of undeclared identifier 'sys'", "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+53..56 meets a claim of the plan (fail closed)"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f()")),
    ("withext", FLAT, "namespace llvm { int h() { return 0; } }
using namespace llvm;
using namespace sys;
int g() { return f() + h(); }
int main() { return g(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name", "m.cpp: diagnostic: use of undeclared identifier 'f'", "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+94..97 meets a claim of the plan (fail closed)"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f()")),
    ("func", FLAT, "int main() { using namespace llvm; using namespace sys; return f(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name", "m.cpp: diagnostic: use of undeclared identifier 'f'", "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+66..69 meets a claim of the plan (fail closed)"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f()")),
    ("func2", FLAT, "using namespace llvm;
int main() { using namespace sys; return f(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name", "m.cpp: diagnostic: use of undeclared identifier 'f'", "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+66..69 meets a claim of the plan (fail closed)"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f()")),
    ("alias", FLAT, "namespace L = llvm;
using namespace L;
using namespace sys;
int main() { return f(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name", "m.cpp: diagnostic: use of undeclared identifier 'f'", "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+70..73 meets a claim of the plan (fail closed)"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f()")),
    ("alias2", FLAT, "namespace S = llvm::sys;
using namespace llvm;
using namespace S;
int main() { return f(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f()")),
    ("anon", FLAT, "namespace {
using namespace llvm;
using namespace sys;
int t() { return f(); }
}
int main() { return t(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name", "m.cpp: diagnostic: use of undeclared identifier 'f'", "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+65..68 meets a claim of the plan (fail closed)"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f()")),
    ("via-o", FLAT, "namespace o { using namespace llvm; }
using namespace o;
using namespace sys;
int main() { return f(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name", "m.cpp: diagnostic: use of undeclared identifier 'f'", "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+88..91 meets a claim of the plan (fail closed)"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f()")),
    ("via-two", FLAT, "namespace o { using namespace llvm; }
using namespace o;
using namespace llvm;
using namespace sys;
int main() { return f(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name", "m.cpp: diagnostic: use of undeclared identifier 'f'", "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+110..113 meets a claim of the plan (fail closed)"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f()")),
    ("macro-first", FLAT, "#define U using namespace llvm;
U
using namespace sys;
int main() { return f(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name", "m.cpp: diagnostic: use of undeclared identifier 'f'", "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+65..68 meets a claim of the plan (fail closed)"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f()")),
    ("macro-second", FLAT, "#define U using namespace sys;
using namespace llvm;
U
int main() { return f(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f()")),
    ("hdr-split", FLAT, r#"using namespace llvm;
#include "u.h"
int main() { return f(); }"#, &[("u.h", "using namespace sys;")], Stays(&["m.cpp: diagnostic: expected namespace name", "m.cpp: diagnostic: use of undeclared identifier 'f'", "m.cpp: map_failed: requalify: a directive retarget at FileId(3)+16..19 meets a claim of the plan (fail closed)"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f()")),
    ("tw-msys-other", FLAT, "int f(int);
namespace o { namespace msys { inline int f(long) { return 1; } } }
using namespace llvm;
using namespace sys;
using namespace o;
int main() { return f(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name", "m.cpp: diagnostic: no matching function for call to 'f'", "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+133..136 meets a claim of the plan (fail closed)"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f()")),
    ("tw-msys-before", FLAT, "namespace o { namespace msys { inline int f() { return 1; } } }
using namespace o;
using namespace llvm;
using namespace sys;
int main() { return f(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name", "m.cpp: diagnostic: use of undeclared identifier 'f'", "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+136..139 meets a claim of the plan (fail closed)"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f()")),
    ("tw-global-msys", FLAT, "namespace msys { inline int f() { return 1; } }
using namespace llvm;
using namespace sys;
int main() { return f(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name", "m.cpp: diagnostic: use of undeclared identifier 'f'", "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+101..104 meets a claim of the plan (fail closed)"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f()")),
    ("tw-fallback-ns", FLAT, "namespace o { template<class... T> int f(T...) { return 1; } }
using namespace o;
using namespace llvm;
using namespace sys;
int main() { return f(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name", "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+135..138 meets a claim of the plan (fail closed)"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f()")),
    ("qualified", FLAT, "using namespace llvm::sys;
int g() { return f(); }
int main() { return g(); }", &[], Moves),
    ("inside", FLAT, "namespace llvm { using namespace sys; int g() { return f(); } }
int main() { return llvm::g(); }", &[], Moves),
    ("alias-q", FLAT, "namespace L = llvm;
using namespace L::sys;
int main() { return f(); }", &[], Moves),
    ("sub-q", NESTED, "using namespace llvm;
using namespace llvm::sys::fs;
int main() { return f(); }", &[], Moves),
    ("sub-in", NESTED, "namespace llvm { using namespace sys::fs; int g() { return f(); } }
int main() { return llvm::g(); }", &[], Moves),
    ("sub2", &[], "using namespace llvm;
using namespace sys;
using namespace fs;
int main() { return f() + e(); }", &[("a.h", "#pragma once
namespace llvm { namespace sys { int f(); namespace fs { int e(); } } }"), ("d.cpp", r#"#include "a.h"
namespace llvm { namespace sys { int f() { return 3; } namespace fs { int e() { return 4; } } } }"#)], Stays(&["m.cpp: diagnostic: expected namespace name x2", "m.cpp: diagnostic: use of undeclared identifier 'e'", "m.cpp: diagnostic: use of undeclared identifier 'f'", "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+53..56 meets a claim of the plan (fail closed)"], "diagnostic: expected namespace name: all that m.cpp reads: llvm::sys::f(); llvm::sys::fs::e()")),
    ("via-moved", BACK, "using namespace llvm::sys::z;
using namespace sys;
int main() { return f(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name", "m.cpp: diagnostic: no member named 'sys' in namespace 'llvm'", "m.cpp: diagnostic: use of undeclared identifier 'f'", "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+61..64 meets a claim of the plan (fail closed)"], "diagnostic: no member named 'sys' in namespace 'llvm': all that m.cpp reads: llvm::sys::f()")),
    ("via-moved-func", BACK, "using namespace llvm::sys::z;
int main() { using namespace sys; return f(); }", &[], Stays(&["m.cpp: diagnostic: expected namespace name", "m.cpp: diagnostic: no member named 'sys' in namespace 'llvm'", "m.cpp: diagnostic: use of undeclared identifier 'f'", "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+74..77 meets a claim of the plan (fail closed)"], "diagnostic: no member named 'sys' in namespace 'llvm': all that m.cpp reads: llvm::sys::f()")),
    ("in-moved", &[], "int main() { return llvm::sys::e(); }", &[("a.h", "#pragma once
namespace llvm { namespace sys { int f(); int e(); } }"), ("d.cpp", r#"#include "a.h"
using namespace llvm;
namespace llvm { namespace sys { namespace x { using namespace sys; int q() { return f(); } } int f() { return 7; } int e() { return x::q(); } } }"#)], Moves),
    ("vo-call", AROUND, "using namespace llvm::sys::z;
int main() { return sys::f(); }", &[], Moves),
    ("vo-qual", AROUND, "using namespace llvm::sys::z;
using namespace llvm::sys;
int main() { return f(); }", &[], Moves),
    ("vo-decl", AROUND, "using namespace llvm::sys::z;
using sys::f;
int main() { return f(); }", &[], Moves),
    ("sub", NESTED, "using namespace llvm;
using namespace sys::fs;
int main() { return f(); }", &[], NoImage),
    ("sub-func", NESTED, "using namespace llvm;
int main() { using namespace sys::fs; return f(); }", &[], NoImage),
    ("sub3", &[], "using namespace llvm;
using namespace sys::fs::d;
int main() { return f(); }", &[("a.h", "#pragma once
namespace llvm { namespace sys { namespace fs { namespace d { int f(); } } } }"), ("d.cpp", r#"#include "a.h"
namespace llvm { namespace sys { namespace fs { namespace d { int f() { return 7; } } } } }"#)], NoImage),
    ("via-moved-sub", &[], "using namespace llvm::sys::z;
using namespace sys::fs;
int main() { return f(); }", &[("a.h", "#pragma once
namespace llvm { namespace sys { namespace fs { int f(); } namespace z { using namespace llvm; } } }"), ("d.cpp", r#"#include "a.h"
namespace llvm { namespace sys { namespace fs { int f() { return 7; } } } }"#)], NoImage),
    ("fob", &[], "using namespace llvm;
using namespace llvm::sys;
namespace { struct B { int c() { using namespace sys::fs; M m{0}; return f() + m.x; } }; }
int main() { return B{}.c(); }", &[("a.h", "#pragma once
namespace llvm { namespace sys { namespace fs { int f(); } struct M { int x; }; } }"), ("d.cpp", r#"#include "a.h"
namespace llvm { namespace sys { namespace fs { int f() { return 7; } } } }"#)], NoImage),
    ("closure", MEMBERS, "namespace {
using namespace llvm;
using namespace sys;
int t() { return P::a() + sys::P::b(4) + f() - 3; }
}
int main() { return t(); }", &[("p.inc", "using namespace llvm;
using namespace sys;
int P::a() { return 3 + h(); }
int P::b(int x) { return x; }
int llvm::sys::f() { return P::a(); }
int llvm::h() { return 0; }"), ("p.cpp", r#"#include "a.h"
using namespace llvm;
using namespace sys;
#include "p.inc""#)], NoImage),
    ("twice", MEMBERS, "using namespace llvm;
using namespace sys;
using namespace llvm;
using namespace sys;
int P::a() { return 7 + h(); }
int P::b(int x) { return x; }
int llvm::sys::f() { return P::a(); }
int llvm::h() { return 0; }
int main() { return f(); }", &[], NoImage),
    ("member", MEMBERS, "using namespace llvm;
using namespace sys;
int P::a() { return 7 + h(); }
int P::b(int x) { return x; }
int llvm::sys::f() { return P::a(); }
int llvm::h() { return 0; }
int main() { return f(); }", &[], NoImage),
    ("step-dir", DEEP, "using namespace llvm::sys::z;
using namespace sys::fs;
int main() { return f(); }", &[], NoImage),
    ("step-dir-fn", DEEP, "using namespace llvm::sys::z;
int main() { using namespace sys::fs; return f(); }", &[], NoImage),
    ("step-call", DEEP, "using namespace llvm::sys::z;
int main() { return sys::fs::f(); }", &[], Moves),
    ("step-decl", DEEP, "using namespace llvm::sys::z;
using sys::fs::f;
int main() { return f(); }", &[], Moves),
    ("step-mix", DEEP, "using namespace llvm::sys::z;
using namespace sys::fs;
int g() { return sys::fs::f(); }
int main() { return g(); }", &[], NoImage),
    ("step-deep", NESTED, "namespace w { using namespace llvm; }
namespace x { using namespace w; }
using namespace x;
using namespace sys::fs;
int main() { return f(); }", &[], NoImage),
    ("step-hdr", NESTED, r#"using namespace llvm;
#include "u.h"
int k();
int main() { return f() + k(); }"#, &[("u.h", "using namespace sys::fs;"), ("k.cpp", r#"#include "a.h"
namespace llvm {
#include "u.h"
int kk() { return f(); } }
int k() { return llvm::kk() - 7; }"#)], NoImage),
];

/// The target of a `using namespace` is found through another directive, in
/// each way a program can write that. What cannot be written is skipped and
/// listed. No reader is frozen for it, only what stays is pinned, and no run
/// fails.
fn directives(wanted: fn(&Directive) -> bool) {
    for (name, shared, body, own, end) in DIRECTIVES.iter().filter(|row| wanted(&row.4)) {
        let files = [*shared, *own].concat();
        let run = directive(name, &files, body);
        let c = report(&run.summary).get("judged_control").unwrap();
        let why = c.get("why").and_then(Value::as_str);
        let stop = match end {
            Moves => "refusal_free",
            Stays(first, kept) => {
                answered(&run.root, &run.summary, first, "base_verified", &[kept]);
                "base_verified"
            }
            NoImage => "pass_abandoned",
        };
        assert_eq!(run.stop(), stop, "{name}: {c:?}");
        assert_eq!(run.patch.is_empty(), !matches!(end, Moves), "{name}: {}", run.patch);
        let abandoned = why.is_some_and(|why| !why.is_empty());
        assert_eq!(abandoned, matches!(end, NoImage), "{name}: {c:?}");
    }
}

fn directive(name: &str, files: &[(&str, &str)], body: &str) -> Run {
    let main = format!("#include \"a.h\"\n{body}\n");
    let options = ["--judged-control", "--from", "llvm::sys", "--to", "llvm::msys"];
    let run = migrate(&format!("wp584-directive-{name}"), &main, files, "", &options, None);
    assert!(rows(&run.summary, "frozen_observers").is_empty(), "{name}");
    let pins = stays(&run.summary).iter().map(|stay| stay.0.len() as u64).sum();
    assert_eq!(get_u64(&run.summary, "pins_added"), Some(pins), "{name}");
    run
}

#[test]
fn wp584_a_directive_that_can_follow_its_target_is_published() {
    directives(|end| matches!(end, Moves));
}

/// What the directive looks for stays, with all that the reader reads.
#[test]
fn wp584_a_directive_that_cannot_follow_its_target_freezes_no_reader() {
    directives(|end| matches!(end, Stays(..)));
}

/// STATED LIMIT, not wanted behaviour (WP-693). Nothing can stay for the
/// opening that has the directive: no unit is in it. It moves, and with it the
/// way to the alias's target.
#[test]
fn wp584_limit_an_alias_behind_a_directive_in_a_moving_opening_is_rejected() {
    let body = "using namespace llvm::sys::z;
namespace S = sys::fs;
int main() { return S::f(); }";
    let run = directive("step-alias", DEEP, body);
    let first = [
        "m.cpp: diagnostic: use of undeclared identifier 'S'",
        "m.cpp: diagnostic: use of undeclared identifier 'sys'",
    ];
    let stays = "refused_name: llvm::sys::fs::f()";
    answered(&run.root, &run.summary, &first, "rejected", &[stays]);
    let c = report(&run.summary).get("judged_control").unwrap();
    assert_eq!(rejection(c.get("unpublished").unwrap()), first);
    assert!(run.patch.is_empty(), "{}", run.patch);
    same_value("c++23", &run.root, &run.summary, 7);
}

/// Every unit stays, and still the run writes: the opening of the directive
/// has no unit that could stay, so it moves as the plan says, and the
/// directives of `m.cpp` have to follow it. The edit is right and of no use.
#[test]
fn wp584_an_edit_without_a_mover_is_published() {
    let body = "using namespace llvm::sys::z;
using namespace sys;
using namespace fs;
int main() { return f(); }";
    let run = directive("step-two", DEEP, body);
    let first = [
        "m.cpp: diagnostic: expected namespace name x2",
        "m.cpp: diagnostic: no member named 'sys' in namespace 'llvm'",
        "m.cpp: diagnostic: use of undeclared identifier 'f'",
        "m.cpp: map_failed: requalify: a directive retarget at FileId(0)+61..64 \
         meets a claim of the plan (fail closed)",
    ];
    let stays = "diagnostic: no member named 'sys' in namespace 'llvm': \
                 all that m.cpp reads: llvm::sys::fs::f()";
    answered(&run.root, &run.summary, &first, "refusal_free", &[stays]);
    assert!(run.side("movers").is_empty(), "{:?}", run.summary);
    let edits = run.patch.lines().filter(|l| l.starts_with(['+', '-']));
    let edits: Vec<_> = edits.filter(|l| !l.starts_with("+++") && !l.starts_with("---")).collect();
    assert_eq!(
        edits,
        [
            "-namespace llvm { namespace sys { namespace z { using namespace o; } } }",
            "+namespace llvm { namespace msys { namespace z { using namespace o; } } }",
            "-using namespace sys;",
            "-using namespace fs;",
            "+using namespace ::llvm::sys; using namespace ::llvm::msys;",
            "+using namespace ::llvm::sys::fs;",
        ]
    );
    same_value("c++23", &run.root, &run.summary, 7);
}

/// Already the first image cannot be built. That is an answer about these
/// edits and no failure of the run.
#[test]
fn wp584_a_first_image_that_cannot_be_built_ends_the_run_with_the_reason() {
    directives(|end| matches!(end, NoImage));
}
