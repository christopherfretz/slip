//! WP-584. Programs whose wrong images build, or fail only at the link. The
//! judged control publishes an image that keeps the program's value, or none.
use super::wp463_ladders::{report, rows};
use super::wp571_split::{Run, migrate_within};
use super::wp584_control::migrate;
use super::wp636_stays::{first_search, stays};
use super::*;

/// How the run ends. `migrate` links and runs the program before the run and
/// from the published image, and both must return the same value.
enum End {
    Published,
    /// Nothing is published, and only verify's answer stands in the way.
    Unverified,
    /// Nothing is published, and a reader's row has this reason.
    Row(&'static str),
    /// The first search ends with this row. This unit then stays, and the
    /// judgment of that image ends the run (WP-636).
    Stays(&'static str, &'static str, &'static End),
}
use End::{Published, Row, Stays, Unverified};

struct Case {
    name: &'static str,
    main: &'static str,
    extra: &'static [(&'static str, &'static str)],
    policy: &'static str,
    end: End,
}

fn check(family: &str, cases: &[Case]) {
    for Case { name, main, extra, policy, end } in cases {
        let tag = format!("wp584-{family}-{name}");
        let judged = |rounds, tag: &str| {
            migrate_within(rounds, tag, main, extra, policy, &["--judged-control"], None)
        };
        let run = judged(5, &tag);
        let Stays(reason, unit, last) = end else {
            assert!(stays(&run.summary).is_empty(), "{tag}: {:?}", run.summary);
            ends(&tag, &run, "rejected", end);
            continue;
        };
        let kept: Vec<_> =
            stays(&run.summary).into_iter().map(|(units, why, _)| (units, why)).collect();
        assert_eq!(kept, [(vec![*unit], *reason)], "{tag}");
        ends(&tag, &run, "rejected", last);
        // Without a judgment left no unit can stay, and nothing is published
        // either.
        let tag = format!("{tag}-first");
        let run = judged(first_search(&run.summary), &tag);
        assert!(stays(&run.summary).is_empty(), "{tag}: {:?}", run.summary);
        ends(&tag, &run, "budget_exhausted", &Row(reason));
    }
}

fn ends(tag: &str, run: &Run, stop: &str, end: &End) {
    let c = report(&run.summary).get("judged_control").unwrap();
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
    let expected = if let Row(reason) = end { reason } else { "unverified" };
    assert!(reasons.contains(&expected), "{tag}: {reasons:?}");
    assert_eq!(alone, matches!(end, Unverified), "{tag}: {reasons:?}");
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
        end: Row("finding"),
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
        end: Row("finding"),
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
        end: Row("finding"),
    },
    Case {
        name: "requires-overload-stays",
        main: "namespace legacy { struct A {}; int f(void*); }
namespace legacy { template <class T> int call(T x) { if constexpr (requires { f(x); }) return 9; else return 4; } }
namespace legacy { inline int f(A) { return 1; } }
int main() { return legacy::call(legacy::A{}); }",
        extra: &[],
        policy: "stay legacy::f(legacy::A)",
        end: Unverified,
    },
    Case {
        name: "requires-all-move",
        main: "namespace legacy { struct A {}; int f(void*); }
namespace legacy { template <class T> int call(T x) { if constexpr (requires { f(x); }) return 9; else return 4; } }
namespace legacy { inline int f(A) { return 1; } }
int main() { return legacy::call(legacy::A{}); }",
        extra: &[],
        policy: "",
        end: Published,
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
        end: Published,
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
        end: Row("finding"),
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
        end: Row("finding"),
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
        end: Row("finding"),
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
        end: Row("finding"),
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
        end: Row("diagnostic"),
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
        end: Row("diagnostic"),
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
        end: Unverified,
    },
    Case {
        name: "other-namespace",
        main: "namespace legacy { struct A { int n; }; }
namespace g { template<class T> int swp(T&, T&) { return 4; } template<class T> int call(T a) { return swp(a, a); } }
namespace legacy { inline int swp(A&, A&) { return 9; } }
int main() { return g::call(legacy::A{1}); }",
        extra: &[],
        policy: "stay legacy::A",
        end: Unverified,
    },
    Case {
        name: "other-namespace-overload-stays",
        main: "namespace legacy { struct A { int n; }; }
namespace g { template<class T> int swp(T&, T&) { return 4; } template<class T> int call(T a) { return swp(a, a); } }
namespace legacy { inline int swp(A&, A&) { return 9; } }
int main() { return g::call(legacy::A{1}); }",
        extra: &[],
        policy: "stay legacy::swp",
        end: Unverified,
    },
    Case {
        name: "other-namespace-requires",
        main: "namespace legacy { struct A { int n; }; }
namespace g { template<class T> int call(T a) { if constexpr (requires { swp(a, a); }) return 9; else return 4; } }
namespace legacy { inline int swp(A&, A&) { return 9; } }
int main() { return g::call(legacy::A{1}); }",
        extra: &[],
        policy: "stay legacy::A",
        end: Unverified,
    },
    Case {
        name: "other-namespace-requires-overload-stays",
        main: "namespace legacy { struct A { int n; }; }
namespace g { template<class T> int call(T a) { if constexpr (requires { swp(a, a); }) return 9; else return 4; } }
namespace legacy { inline int swp(A&, A&) { return 9; } }
int main() { return g::call(legacy::A{1}); }",
        extra: &[],
        policy: "stay legacy::swp",
        end: Unverified,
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
        end: Unverified,
    },
    Case {
        name: "template-in-read-only-header",
        main: r#"#include "dep/h.h"
namespace legacy { struct A { int n; }; inline int swp(A&, A&) { return 9; } }
int main() { return g::call(legacy::A{1}); }"#,
        extra: &[("dep/h.h", "#pragma once
namespace g { template<class T> int call(T a) { if constexpr (requires { swp(a, a); }) return 9; else return 4; } }")],
        policy: "stay legacy::swp",
        end: Unverified,
    },
    Case {
        name: "range-for",
        main: "namespace legacy { struct A { int x=4; const int* begin() const { return &x; } const int* end() const { return &x+1; } }; }
namespace legacy { template<class T> int call(T t) { int s=0; for (int i : t) s+=i; return s; } }
int main() { return legacy::call(legacy::A{}); }",
        extra: &[],
        policy: "stay legacy::call",
        end: Published,
    },
];

/// A kept template calls or tests `f` with a type whose namespace finds more
/// overloads than the template sees by itself. An image that moves the type
/// or the later overload alone changes the answer.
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
        end: Unverified,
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
        end: Unverified,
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
        end: Unverified,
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
        end: Row("finding"),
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
        end: Row("finding"),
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
        end: Stays("finding", "legacy::go()", &Row("finding")),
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
        end: Published,
    },
];

/// The found set of a kept name differs between the two namespaces: by a
/// default argument, or because a read-only overload stays.
#[test]
fn wp584_a_found_set_that_changes_with_the_move_is_not_published() {
    check("sets", SETS);
}

const LOCAL_F: &str = "legacy::(anonymous namespace)::f()";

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
        end: Unverified,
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
        end: Unverified,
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
        end: Unverified,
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
        end: Unverified,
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
        end: Unverified,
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
        end: Unverified,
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
        end: Row("diagnostic"),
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
        end: Stays("split", LOCAL_F, &Row("diagnostic")),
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
        end: Stays("split", LOCAL_F, &Row("diagnostic")),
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
        end: Stays("split", LOCAL_F, &Row("diagnostic")),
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
        end: Stays("split", LOCAL_F, &Row("diagnostic")),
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
        end: Stays("split", "legacy::hv(legacy::N)", &Unverified),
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
        end: Stays("split", "legacy::hv(legacy::N)", &Unverified),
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
        end: Stays("split", "legacy::hv(legacy::N)", &Unverified),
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
        end: Stays("split", "legacy::hv(legacy::N)", &Unverified),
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
        end: Stays("split", "legacy::hv(legacy::N)", &Published),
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
        end: Unverified,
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
        end: Unverified,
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
        end: Unverified,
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
        end: Unverified,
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
        end: Unverified,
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
        end: Unverified,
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
        end: Unverified,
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
        end: Row("finding"),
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
        end: Published,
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
        end: Unverified,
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
        end: Unverified,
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
        end: Unverified,
    },
];

/// STATED LIMITS, not wanted behaviour. These images would return the same
/// value, and verify does not accept their readers.
#[test]
fn wp584_limit_right_images_that_verify_does_not_accept_are_not_published() {
    check("right", RIGHT);
}

/// How a run over [`DIRECTIVES`] ends.
#[derive(PartialEq, Debug)]
enum Directive {
    Moves,
    Rejected,
    /// The edits of the first image have no image, and the summary says why.
    NoImage,
}
use Directive::{Moves, NoImage, Rejected};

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
int main() { return g(); }", &[], Rejected),
    ("qualuse", FLAT, "using namespace llvm;
using namespace sys;
int g() { return sys::f(); }
int main() { return g(); }", &[], Rejected),
    ("withext", FLAT, "namespace llvm { int h() { return 0; } }
using namespace llvm;
using namespace sys;
int g() { return f() + h(); }
int main() { return g(); }", &[], Rejected),
    ("func", FLAT, "int main() { using namespace llvm; using namespace sys; return f(); }", &[], Rejected),
    ("func2", FLAT, "using namespace llvm;
int main() { using namespace sys; return f(); }", &[], Rejected),
    ("alias", FLAT, "namespace L = llvm;
using namespace L;
using namespace sys;
int main() { return f(); }", &[], Rejected),
    ("alias2", FLAT, "namespace S = llvm::sys;
using namespace llvm;
using namespace S;
int main() { return f(); }", &[], Rejected),
    ("anon", FLAT, "namespace {
using namespace llvm;
using namespace sys;
int t() { return f(); }
}
int main() { return t(); }", &[], Rejected),
    ("via-o", FLAT, "namespace o { using namespace llvm; }
using namespace o;
using namespace sys;
int main() { return f(); }", &[], Rejected),
    ("via-two", FLAT, "namespace o { using namespace llvm; }
using namespace o;
using namespace llvm;
using namespace sys;
int main() { return f(); }", &[], Rejected),
    ("macro-first", FLAT, "#define U using namespace llvm;
U
using namespace sys;
int main() { return f(); }", &[], Rejected),
    ("macro-second", FLAT, "#define U using namespace sys;
using namespace llvm;
U
int main() { return f(); }", &[], Rejected),
    ("hdr-split", FLAT, r#"using namespace llvm;
#include "u.h"
int main() { return f(); }"#, &[("u.h", "using namespace sys;")], Rejected),
    ("tw-msys-other", FLAT, "int f(int);
namespace o { namespace msys { inline int f(long) { return 1; } } }
using namespace llvm;
using namespace sys;
using namespace o;
int main() { return f(); }", &[], Rejected),
    ("tw-msys-before", FLAT, "namespace o { namespace msys { inline int f() { return 1; } } }
using namespace o;
using namespace llvm;
using namespace sys;
int main() { return f(); }", &[], Rejected),
    ("tw-global-msys", FLAT, "namespace msys { inline int f() { return 1; } }
using namespace llvm;
using namespace sys;
int main() { return f(); }", &[], Rejected),
    ("tw-fallback-ns", FLAT, "namespace o { template<class... T> int f(T...) { return 1; } }
using namespace o;
using namespace llvm;
using namespace sys;
int main() { return f(); }", &[], Rejected),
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
namespace llvm { namespace sys { int f() { return 3; } namespace fs { int e() { return 4; } } } }"#)], Rejected),
    ("via-moved", BACK, "using namespace llvm::sys::z;
using namespace sys;
int main() { return f(); }", &[], Rejected),
    ("via-moved-func", BACK, "using namespace llvm::sys::z;
int main() { using namespace sys; return f(); }", &[], Rejected),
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
    ("step-alias", DEEP, "using namespace llvm::sys::z;
namespace S = sys::fs;
int main() { return S::f(); }", &[], Rejected),
    ("step-call", DEEP, "using namespace llvm::sys::z;
int main() { return sys::fs::f(); }", &[], Moves),
    ("step-decl", DEEP, "using namespace llvm::sys::z;
using sys::fs::f;
int main() { return f(); }", &[], Moves),
    ("step-two", DEEP, "using namespace llvm::sys::z;
using namespace sys;
using namespace fs;
int main() { return f(); }", &[], Rejected),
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
/// listed. No reader is frozen for it, and no run fails.
fn directives(wanted: &Directive) {
    for (name, shared, body, own, end) in DIRECTIVES.iter().filter(|row| row.4 == *wanted) {
        let (files, main) = ([*shared, *own].concat(), format!("#include \"a.h\"\n{body}\n"));
        let options = ["--judged-control", "--from", "llvm::sys", "--to", "llvm::msys"];
        let tag = format!("wp584-directive-{name}");
        let run = migrate(&tag, &main, &files, "", &options, None);
        assert!(rows(&run.summary, "frozen_observers").is_empty(), "{tag}");
        assert_eq!(get_u64(&run.summary, "pins_added"), Some(0), "{tag}");
        let c = report(&run.summary).get("judged_control").unwrap();
        let stop = match end {
            Moves => "refusal_free",
            Rejected => "rejected",
            NoImage => "pass_abandoned",
        };
        assert_eq!(run.stop(), stop, "{tag}: {c:?}");
        assert_eq!(run.patch.is_empty(), *end != Moves, "{tag}: {}", run.patch);
        let why = c.get("why").and_then(Value::as_str);
        assert_eq!(why.is_some_and(|why| !why.is_empty()), *end == NoImage, "{tag}: {c:?}");
    }
}

#[test]
fn wp584_a_directive_that_can_follow_its_target_is_published() {
    directives(&Moves);
}

#[test]
fn wp584_a_directive_that_cannot_follow_its_target_freezes_no_reader() {
    directives(&Rejected);
}

/// Already the first image cannot be built. That is an answer about these
/// edits and no failure of the run.
#[test]
fn wp584_a_first_image_that_cannot_be_built_ends_the_run_with_the_reason() {
    directives(&NoImage);
}
