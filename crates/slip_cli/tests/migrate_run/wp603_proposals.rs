//! WP-603. Names no lookup can answer for before the image exists: a macro
//! body's, a dependent argument's, and a directive's original text. The
//! judged search tries them, and only its judgment of the image decides.
use super::emitted_ends::refused;
use super::wp463_ladders::{report, rows};
use super::wp512_created::verify_report;
use super::wp571_split::{Run, migrate, migrate_at, migrate_values, migrate_within};
use super::wp636_proposals::first_run;
use super::wp636_stays::{answered, rejection, same_value};
use super::*;
use std::collections::BTreeSet;

const JUDGED: &[&str] =
    &["--judged-control", "--outcome-digest", "only", "--from", "llvm", "--to", "mason"];

/// How the run ends. `migrate` links and runs the program before the run and
/// from the published image, and both must return the same value.
enum End {
    /// Verify accepts the image, and these are the lines the patch adds, but
    /// for the ones which only open or close a namespace.
    Published(&'static [&'static str]),
    /// As above, and verify accepts one reader by outcome instead of strictly.
    ByOutcome(&'static [&'static str]),
    /// Nothing is published by the first search: the readers have these rows.
    Rejected(&'static [&'static str]),
    /// Nothing is published: every reader accepts, a spelling check does not.
    Gate,
}
use End::{ByOutcome, Gate, Published, Rejected};

struct Case {
    name: &'static str,
    main: &'static str,
    extra: &'static [(&'static str, &'static str)],
    policy: &'static str,
    /// The images compiled and compared before the end.
    judged: u64,
    end: End,
}

fn added(patch: &str) -> Vec<&str> {
    patch
        .lines()
        .filter(|line| !line.starts_with("+++"))
        .filter_map(|line| line.strip_prefix('+'))
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter(|line| {
            line.contains("mason::")
                || !["namespace ", "}", "#pragma"].iter().any(|start| line.starts_with(start))
        })
        .collect()
}

fn judgments(run: &Run) -> u64 {
    get_u64(report(&run.summary).get("judged_control").unwrap(), "judgments").unwrap()
}

/// Verify accepts every reader of the published image, `outcome` of them by
/// outcome.
fn verified(run: &Run, outcome: u64) -> Value {
    let (code, doc) = verify_report(&run.root, &run.summary, "declared.decl");
    let readers = doc.get("observers").unwrap();
    let count = |name| get_u64(readers, name).unwrap();
    assert_eq!(count("verified_by_outcome"), outcome, "{doc:?}");
    assert_eq!(count("mismatch"), outcome, "{doc:?}");
    assert_eq!(count("verified") + count("unchanged") + outcome, count("selected"), "{doc:?}");
    assert_eq!(code != 0, outcome != 0, "{doc:?}");
    doc
}

fn check(family: &str, cases: &[Case]) {
    for Case { name, main, extra, policy, judged, end } in cases {
        let tag = format!("wp603-{family}-{name}");
        let (run, stop) = match end {
            Published(_) | ByOutcome(_) => {
                (migrate(&tag, main, extra, policy, JUDGED, None), "refusal_free")
            }
            Rejected(_) | Gate => first_run("c++20", &tag, main, extra, policy, JUDGED),
        };
        assert_eq!(get_u64(&run.summary, "pins_added"), Some(0), "{tag}");
        assert!(rows(&run.summary, "frozen_observers").is_empty(), "{tag}");
        assert_eq!(run.stop(), stop, "{tag}: {:?}", run.summary);
        assert_eq!(judgments(&run), *judged, "{tag}");
        if let Published(lines) | ByOutcome(lines) = end {
            assert_eq!(added(&run.patch), *lines, "{tag}");
            verified(&run, matches!(end, ByOutcome(_)).into());
            continue;
        }
        assert!(run.patch.is_empty(), "{tag}: {}", run.patch);
        let expected = if let Rejected(rows) = end { rows } else { &[][..] };
        let why = report(&run.summary).get("judged_control").unwrap().get("unpublished");
        assert_eq!(rejection(why.unwrap()), *expected, "{tag}");
    }
}

/// A macro body whose name the image lookup does not answer.
const BODY: &[Case] = &[
    Case {
        name: "constant-under-a-condition",
        main: r#"#include "h.h"
using namespace llvm;
enum { A = 3, B = 4 };
static cl::Vals v(clEnumVal(A, "a"), clEnumValN(B, "b", "b"));
int main() { return v.s; }
"#,
        extra: &[("h.h", r"#pragma once
namespace llvm { namespace cl {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace cl { struct OV { const char *N; int V; const char *D; }; struct Vals { Vals(OV a, OV b) : s(a.V + b.V) {} int s; }; } }
#define clEnumVal(E, D) \
  llvm::cl::OV { #E, int(E), D }
#define clEnumValN(E, F, D) \
  llvm::cl::OV { F, int(E), D }
")],
        policy: "",
        judged: 1,
        end: Published(&["::mason::cl::OV { #E, int(E), D }", "::mason::cl::OV { F, int(E), D }", "using namespace mason;"]),
    },
    Case {
        name: "dependent-argument",
        main: r#"#include "h.h"
using namespace llvm;
template <class T> int f(T t) { return TAKE(t); }
int main() { return f(llvm::detail::A{3}); }
"#,
        extra: &[("h.h", "#pragma once
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { struct A { long v; }; inline int Take(A a) { return int(a.v); } } }

#define TAKE(E) llvm::detail::Take(E)
")],
        policy: "",
        judged: 2,
        end: Published(&["#define TAKE(E) ::mason::detail::Take(E)", "using namespace ::mason;", "int main() { return f(mason::detail::A{3}); }"]),
    },
    Case {
        name: "type",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return TAKE(3); }
"#,
        extra: &[("h.h", "#pragma once
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { struct H { int v; }; } }
#define TAKE(E) llvm::detail::H{E}.v
")],
        policy: "",
        judged: 2,
        end: Published(&["#define TAKE(E) ::mason::detail::H{E}.v", "using namespace ::mason;"]),
    },
    Case {
        name: "owned-macro-in-a-read-only-file",
        main: r#"#include "h.h"
using namespace llvm;
#include "dep/r.h"
int main() { return TAKE(3) + ro(); }
"#,
        extra: &[("dep/r.h", "inline int ro() { return TAKE(4); }
"), ("h.h", "#pragma once
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(long e) { return int(e); } } }

#define TAKE(E) llvm::detail::Take(E)
")],
        policy: "",
        judged: 2,
        end: Published(&["#define TAKE(E) ::mason::detail::Take(E)", "using namespace ::mason;"]),
    },
    Case {
        name: "two-readers",
        main: r#"#include "h.h"
using namespace llvm;
int g();
int main() { return TAKE(3) * 10 + g(); }
"#,
        extra: &[("h.h", "#pragma once
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(long e) { return int(e); } } }

#define TAKE(E) llvm::detail::Take(E)
"), ("k.cpp", r#"#include "h.h"
using namespace llvm;
int g() { return TAKE(3); }
"#)],
        policy: "",
        judged: 2,
        end: Published(&["#define TAKE(E) ::mason::detail::Take(E)", "using namespace ::mason;", "using namespace ::mason;"]),
    },
    Case {
        name: "stringized-by-another-macro",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return EXPECT_THAT_ERROR(3, 3); }
"#,
        extra: &[("h.h", r"#pragma once
#define EXPECT_THAT(value, matcher) check(#value, value, matcher)
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { struct H { int v; }; inline H Take(int e) { return H{e}; } } }
#define EXPECT_THAT_ERROR(Err, M) \
  EXPECT_THAT(llvm::detail::Take(Err), M)
template <class T, class M> int check(const char *, T t, M m) { return t.v == m ? 0 : 1; }
")],
        policy: "",
        judged: 2,
        end: Published(&["EXPECT_THAT(::mason::detail::Take(Err), M)", "using namespace ::mason;"]),
    },
    Case {
        name: "stringized-only",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return TAKE(3); }
"#,
        extra: &[("h.h", "#pragma once
#define EXPECT(v) check(#v, 3)
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(int e) { return e; } } }
#include <cstdio>
inline int check(const char *s, int v) { std::puts(s); return v; }
#define TAKE(E) EXPECT(llvm::detail::Take(E))
")],
        policy: "",
        judged: 2,
        end: Published(&["using namespace ::mason;"]),
    },
    Case {
        name: "table-of-constants",
        main: r#"#include "cl.h"
using namespace llvm;
enum Level { O0, Opt1, Best3 };
static cl::ValuesClass V = cl::values(clEnumVal(Opt1, "one"), clEnumValN(Best3, "b3", "best"));
int k();
int main() { return V.sum() + k(); }
"#,
        extra: &[("cl.h", r"#pragma once
#include <initializer_list>
namespace llvm {
struct StringRef { const char *p; StringRef(const char *s) : p(s) {} int n() const { int i = 0; while (p[i]) ++i; return i; } };
namespace cl {
struct OptionEnumValue { StringRef Name; int Value; StringRef Description; };
#define clEnumVal(ENUMVAL, DESC)                                               \
  llvm::cl::OptionEnumValue { #ENUMVAL, int(ENUMVAL), DESC }
#define clEnumValN(ENUMVAL, FLAGNAME, DESC)                                    \
  llvm::cl::OptionEnumValue { FLAGNAME, int(ENUMVAL), DESC }
class ValuesClass {
  int s = 0;
public:
  ValuesClass(std::initializer_list<OptionEnumValue> O) { for (auto &V : O) s += V.Value * V.Name.n() + V.Description.n(); }
  int sum() const { return s; }
};
template <typename... OptsTy> ValuesClass values(OptsTy... Options) { return ValuesClass({Options...}); }
} }
"), ("k.cpp", r#"#include "cl.h"
using namespace llvm;
enum Level { O0, Opt1, Best3 };
static cl::ValuesClass V = cl::values(clEnumVal(Opt1, "one"), clEnumValN(Best3, "b3", "best"));
int k() { return V.sum() * 2; }
"#)],
        policy: "",
        judged: 1,
        end: Published(&["::mason::cl::OptionEnumValue { #ENUMVAL, int(ENUMVAL), DESC }", "::mason::cl::OptionEnumValue { FLAGNAME, int(ENUMVAL), DESC }", "using namespace mason;", "using namespace mason;"]),
    },
    Case {
        name: "qualifier-only",
        main: r#"#include "h.h"
namespace llvm { int spare; }
int f(int x) { switch (x) { CASE(first) return 1; } return 0; }
int g(int);
int main() { return f(0) + 2 * g(1); }
"#,
        extra: &[("dep/a.h", "#pragma once
namespace llvm { namespace Intrinsic { enum Keeper { keep = 42 }; } }
"), ("h.h", r#"#pragma once
#include "dep/a.h"
namespace llvm { namespace Intrinsic {
#if 1
enum ID { first, second };
#endif
} }
using namespace llvm;
#define CASE(x) case Intrinsic::x:
"#), ("k.cpp", r#"#include "h.h"
int g(int x) { switch (x) { CASE(second) return 1; } return 0; }
"#)],
        policy: "",
        judged: 1,
        end: Published(&["using namespace llvm; namespace mason { } using namespace ::mason;", "#define CASE(x) case ::mason::Intrinsic::x:"]),
    },
    Case {
        name: "body-names-a-base-class",
        main: r#"#include "h.h"
using namespace llvm;
DEF(Z);
int main() { Z z; z.v = 3; return z.v; }
"#,
        extra: &[(
            "h.h",
            "#pragma once
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { struct H { int v; }; } }
#define DEF(N) struct N : llvm::detail::H {}
",
        )],
        policy: "",
        judged: 2,
        end: Published(&["#define DEF(N) struct N : ::mason::detail::H {}", "using namespace ::mason;"]),
    },
];

/// Another declaration takes the rooted name of a body.
const BODY_TAKEN: &[Case] = &[
    Case {
        name: "variable",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return TAKE(3); }
"#,
        extra: &[(
            "h.h",
            "#pragma once
namespace mason { inline int detail = 4; }
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(long e) { return int(e); } } }

#define TAKE(E) llvm::detail::Take(E)
",
        )],
        policy: "",
        judged: 1,
        end: Rejected(&[
            "m.cpp: diagnostic: redefinition of 'detail' as different kind of symbol x2",
        ]),
    },
    Case {
        name: "alias",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return TAKE(3); }
"#,
        extra: &[(
            "h.h",
            "#pragma once
namespace o { inline int Take(int) { return 7; } }
namespace mason { namespace detail = ::o; }
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(long e) { return int(e); } } }

#define TAKE(E) llvm::detail::Take(E)
",
        )],
        policy: "",
        judged: 1,
        end: Rejected(&[
            "m.cpp: diagnostic: redefinition of 'detail' as different kind of symbol x2",
            "m.cpp: diagnostic: reference to 'detail' is ambiguous",
        ]),
    },
];

/// A right image leaves the entity where it is. The judged search moves every
/// entity it does not have to keep, so it does not find that image.
const KEEPS_ENTITY: &[Case] = &[
    Case {
        name: "function",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return TAKE(3); }
"#,
        extra: &[(
            "h.h",
            "#pragma once
namespace mason { namespace detail { inline int Take(int) { return 7; } } }
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(long e) { return int(e); } } }

#define TAKE(E) llvm::detail::Take(E)
",
        )],
        policy: "",
        judged: 1,
        end: Rejected(&["m.cpp: finding: Changed"]),
    },
    Case {
        name: "template",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return TAKE(3); }
"#,
        extra: &[(
            "h.h",
            "#pragma once
namespace mason { namespace detail { template <class T> int Take(T) { return 7; } } }
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(long e) { return int(e); } } }

#define TAKE(E) llvm::detail::Take(E)
",
        )],
        policy: "",
        judged: 1,
        end: Rejected(&["m.cpp: finding: Changed"]),
    },
    Case {
        name: "dependent-call",
        main: r#"#include "h.h"
using namespace llvm;
template <class T> int f(T t) { return TAKE(t); }
int main() { return f(3); }
"#,
        extra: &[(
            "h.h",
            "#pragma once
namespace mason { namespace detail { inline int Take(int) { return 7; } } }
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(long e) { return int(e); } } }

#define TAKE(E) llvm::detail::Take(E)
",
        )],
        policy: "",
        judged: 1,
        end: Rejected(&["m.cpp: finding: Changed", "m.cpp: finding: DerivedChanged"]),
    },
    Case {
        name: "read-only-competitor",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return TAKE(3); }
"#,
        extra: &[
            (
                "dep/r.h",
                "namespace mason { namespace detail { inline int Take(int) { return 7; } } }
",
            ),
            (
                "h.h",
                r#"#pragma once
#include "dep/r.h"
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(long e) { return int(e); } } }

#define TAKE(E) llvm::detail::Take(E)
"#,
            ),
        ],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed"]),
    },
    Case {
        name: "one-of-two-readers",
        main: r#"#include "h.h"
using namespace llvm;
int g();
int main() { return TAKE(3) * 10 + g(); }
"#,
        extra: &[
            (
                "h.h",
                "#pragma once
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(long e) { return int(e); } } }

#define TAKE(E) llvm::detail::Take(E)
",
            ),
            (
                "k.cpp",
                r#"namespace mason { namespace detail { inline int Take(int) { return 7; } } }
#include "h.h"
using namespace llvm;
int g() { return TAKE(3); }
"#,
            ),
        ],
        policy: "",
        judged: 1,
        end: Rejected(&["k.cpp: finding: Changed"]),
    },
    Case {
        name: "one-of-two-readers-uninstantiated",
        main: r#"#include "h.h"
using namespace llvm;
int g();
int main() { return TAKE(3) * 10 + g(); }
"#,
        extra: &[
            (
                "h.h",
                "#pragma once
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(long e) { return int(e); } } }

#define TAKE(E) llvm::detail::Take(E)
",
            ),
            (
                "k.cpp",
                r#"namespace mason { namespace detail { inline int Take(int) { return 7; } } }
#include "h.h"
using namespace llvm;
template <class T> int u() { return TAKE(3); }
int g() { return 3; }
"#,
            ),
        ],
        policy: "",
        judged: 1,
        end: Rejected(&["k.cpp: finding: Changed"]),
    },
    Case {
        name: "second-overload-in-one-reader",
        main: r#"#include "h.h"
using namespace llvm;
int g();
int main() { return TAKE(3) + g(); }
"#,
        extra: &[
            (
                "h.h",
                "#pragma once
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(long e) { return int(e); } } }
#ifdef __COUNTER__
#endif
#define TAKE(E) llvm::detail::Take(E)
",
            ),
            (
                "k.cpp",
                r#"#define ALT 1
namespace llvm { namespace detail { inline int Take(int) { return 6; } } }
#include "h.h"
using namespace llvm;
int g() { return TAKE(3); }
"#,
            ),
        ],
        policy: "",
        judged: 2,
        end: Gate,
    },
];

/// A right image declares the moved entity under its old name too. The judged
/// search writes no such declaration.
const WRITES_IMPORT: &[Case] = &[
    Case {
        name: "macro-in-one-reader",
        main: r#"#include "h.h"
using namespace llvm;
int g();
int main() { return TAKE(3) + g(); }
"#,
        extra: &[
            (
                "h.h",
                "#pragma once
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(int e) { return e; } } }
namespace alt { namespace detail { inline int Take(int e) { return 77; } } }
#define TAKE(E) llvm::detail::Take(E)
",
            ),
            (
                "k.cpp",
                r#"#include "h.h"
using namespace llvm;
#define mason alt
int g() { return TAKE(3); }
"#,
            ),
        ],
        policy: "",
        judged: 2,
        end: Rejected(&["k.cpp: finding: Changed"]),
    },
    Case {
        name: "macro-defined-late",
        main: r#"#include "h.h"
using namespace llvm;
#define mason alt
int main() { return TAKE(3); }
"#,
        extra: &[(
            "h.h",
            "#pragma once
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(int e) { return e; } } }
namespace alt { namespace detail { inline int Take(int e) { return 77; } } }
#define TAKE(E) llvm::detail::Take(E)
",
        )],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: diagnostic: use of undeclared identifier 'llvm'"]),
    },
    Case {
        name: "body-token-would-join-a-colon",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return TAKE(0); }
"#,
        extra: &[(
            "h.h",
            "#pragma once
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(long e) { return int(e); } } }
#define TAKE(E) (E?0:llvm::detail::Take(E+3))
",
        )],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: diagnostic: use of undeclared identifier 'llvm'"]),
    },
    Case {
        name: "macro-parameter-named-like-the-new-root",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return TAKE(3); }
"#,
        extra: &[(
            "h.h",
            "#pragma once
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(long e) { return int(e); } } }
#define TAKE(mason) llvm::detail::Take(mason)
",
        )],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: diagnostic: use of undeclared identifier 'llvm'"]),
    },
    Case {
        name: "body-names-two-things",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
#define NEXT(x) (x)
#define CHECK(c) do { (void)(c); { namespace llvm = other; return (c); } } while (false)
template <class T> int call(T x) { CHECK(llvm::pick(x)); return 5; }
int main() { return call(1); }
",
        extra: &[],
        policy: "",
        judged: 1,
        end: Rejected(&["m.cpp: diagnostic: use of undeclared identifier 'llvm'"]),
    },
    Case {
        name: "body-names-two-things-uninstantiated",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
#define NEXT(x) (x)
#define CHECK(c) do { (void)(c); { namespace llvm = other; return (c); } } while (false)
template <class T> int call(T x) { CHECK(llvm::pick(x)); return 5; }
int main() { return 0; }
",
        extra: &[],
        policy: "",
        judged: 1,
        end: Rejected(&["m.cpp: diagnostic: use of undeclared identifier 'llvm'"]),
    },
];

/// A dependent call written in a macro argument.
const ARGUMENT: &[Case] = &[
    Case {
        name: "lambda",
        main: r#"#include "h.h"
int main() { llvm::V<int> v; v.verify(1); return v.n; }
"#,
        extra: &[(
            "h.h",
            r#"#pragma once
#define Check(C, ...) \
  do { if (!(C)) { fail(__VA_ARGS__); return; } } while (false)
namespace llvm {
template <class R, class E> bool is_contained(R &&r, const E &e) { for (auto &x : r) if (x == e) return true; return false; }
template <class T> struct V { int n = 0; void fail(const char *) { n = 9; } void verify(T t) {
  auto f = [&](T u) { T a[] = {t}; Check(llvm::is_contained(a, u), "m"); };
  f(t); } };
}
"#,
        )],
        policy: "",
        judged: 1,
        end: Published(&[
            r#"auto f = [&](T u) { T a[] = {t}; Check(mason::is_contained(a, u), "m"); };"#,
            "int main() { mason::V<int> v; v.verify(1); return v.n; }",
        ]),
    },
    Case {
        name: "no-competitor-for-this-call",
        main: r#"#include "h.h"
llvm::V<int> *p;
int main() { return 0; }
"#,
        extra: &[(
            "h.h",
            r#"#pragma once
#define Check(C, ...) \
  do { if (!(C)) { fail(__VA_ARGS__); return; } } while (false)
namespace mason { template <class E> bool other(E (&&r)[1], const E &e) { return false; }  template <class E> bool other(E (&r)[1], const E &e) { return false; } }
namespace llvm {
template <class R, class E> bool is_contained(R &&r, const E &e) { for (auto &x : r) if (x == e) return true; return false; }
template <class T> struct V { int n = 0; void fail(const char *) { n = 9; } void verify(T t) {
  auto f = [&](T u) { T a[] = {t}; Check(llvm::is_contained(a, u), "m"); };
  f(t); } };
}
"#,
        )],
        policy: "",
        judged: 1,
        end: Published(&[
            r#"auto f = [&](T u) { T a[] = {t}; Check(mason::is_contained(a, u), "m"); };"#,
            "mason::V<int> *p;",
        ]),
    },
    Case {
        name: "argument-dependent-lookup",
        main: r#"#include "h.h"
int main() { llvm::V<x::Y> v; v.verify(x::Y{1}); return v.n; }
"#,
        extra: &[(
            "h.h",
            r#"#pragma once
#define Check(C, ...) \
  do { if (!(C)) { fail(__VA_ARGS__); return; } } while (false)
namespace x { struct Y { int v; bool operator==(const Y &o) const { return v == o.v; } }; template <class R> bool is_contained(R &&, const Y &) { return false; } }
namespace llvm {
template <class R, class E> bool is_contained(R &&r, const E &e) { for (auto &x : r) if (x == e) return true; return false; }

template <class T> struct V { int n = 0; void fail(const char *) { n = 9; } void verify(T t) {
  auto f = [&](T u) { T a[] = {t}; Check(llvm::is_contained(a, u), "m"); };
  f(t); } };
}
"#,
        )],
        policy: "",
        judged: 1,
        end: Published(&[
            r#"auto f = [&](T u) { T a[] = {t}; Check(mason::is_contained(a, u), "m"); };"#,
            "int main() { mason::V<x::Y> v; v.verify(x::Y{1}); return v.n; }",
        ]),
    },
    Case {
        name: "twice",
        main: r#"#include "h.h"
int main() { llvm::V<int> v; v.verify(1); return v.n; }
"#,
        extra: &[(
            "h.h",
            r#"#pragma once
#define Check(C, ...) \
  do { if (!(C) || !(C)) { fail(__VA_ARGS__); return; } } while (false)

namespace llvm {
template <class R, class E> bool is_contained(R &&r, const E &e) { for (auto &x : r) if (x == e) return true; return false; }

template <class T> struct V { int n = 0; void fail(const char *) { n = 9; } void verify(T t) {
  auto f = [&](T u) { T a[] = {t}; Check(llvm::is_contained(a, u), "m"); };
  f(t); } };
}
"#,
        )],
        policy: "",
        judged: 1,
        end: Published(&[
            r#"auto f = [&](T u) { T a[] = {t}; Check(mason::is_contained(a, u), "m"); };"#,
            "int main() { mason::V<int> v; v.verify(1); return v.n; }",
        ]),
    },
    Case {
        name: "read-only-macro",
        main: r#"#include "h.h"
int main() { llvm::V<int> v; v.verify(1); return v.n; }
"#,
        extra: &[
            (
                "dep/c.h",
                r"#pragma once
#define Check(C, ...) \
  do { if (!(C)) { fail(__VA_ARGS__); return; } } while (false)
",
            ),
            (
                "h.h",
                r#"#pragma once
#include "dep/c.h"

namespace llvm {
template <class R, class E> bool is_contained(R &&r, const E &e) { for (auto &x : r) if (x == e) return true; return false; }

template <class T> struct V { int n = 0; void fail(const char *) { n = 9; } void verify(T t) {
  auto f = [&](T u) { T a[] = {t}; Check(llvm::is_contained(a, u), "m"); };
  f(t); } };
}
"#,
            ),
        ],
        policy: "",
        judged: 1,
        end: Published(&[
            r#"auto f = [&](T u) { T a[] = {t}; Check(mason::is_contained(a, u), "m"); };"#,
            "int main() { mason::V<int> v; v.verify(1); return v.n; }",
        ]),
    },
];

/// Another declaration takes both spellings of an argument.
const ARGUMENT_TAKEN: &[Case] = &[
    Case {
        name: "better-overload",
        main: r#"#include "h.h"
int main() { llvm::V<int> v; v.verify(1); return v.n; }
"#,
        extra: &[("h.h", r#"#pragma once
#define Check(C, ...) \
  do { if (!(C)) { fail(__VA_ARGS__); return; } } while (false)
namespace mason { template <class E> bool is_contained(E (&&r)[1], const E &e) { return false; }  template <class E> bool is_contained(E (&r)[1], const E &e) { return false; } }
namespace llvm {
template <class R, class E> bool is_contained(R &&r, const E &e) { for (auto &x : r) if (x == e) return true; return false; }
template <class T> struct V { int n = 0; void fail(const char *) { n = 9; } void verify(T t) {
  auto f = [&](T u) { T a[] = {t}; Check(llvm::is_contained(a, u), "m"); };
  f(t); } };
}
"#)],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed", "m.cpp: finding: DerivedChanged"]),
    },
    Case {
        name: "better-overload-uninstantiated",
        main: r#"#include "h.h"
llvm::V<int> *p;
int main() { return 0; }
"#,
        extra: &[("h.h", r#"#pragma once
#define Check(C, ...) \
  do { if (!(C)) { fail(__VA_ARGS__); return; } } while (false)
namespace mason { template <class E> bool is_contained(E (&&r)[1], const E &e) { return false; }  template <class E> bool is_contained(E (&r)[1], const E &e) { return false; } }
namespace llvm {
template <class R, class E> bool is_contained(R &&r, const E &e) { for (auto &x : r) if (x == e) return true; return false; }
template <class T> struct V { int n = 0; void fail(const char *) { n = 9; } void verify(T t) {
  auto f = [&](T u) { T a[] = {t}; Check(llvm::is_contained(a, u), "m"); };
  f(t); } };
}
"#)],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed"]),
    },
    Case {
        name: "function",
        main: r#"#include "h.h"
int main() { llvm::V<int> v; v.verify(1); return v.n; }
"#,
        extra: &[("h.h", r#"#pragma once
#define Check(C, ...) \
  do { if (!(C)) { fail(__VA_ARGS__); return; } } while (false)
namespace mason { inline bool is_contained(int (&r)[1], const int &e) { return false; } }
namespace llvm {
template <class R, class E> bool is_contained(R &&r, const E &e) { for (auto &x : r) if (x == e) return true; return false; }

template <class T> struct V { int n = 0; void fail(const char *) { n = 9; } void verify(T t) {
  auto f = [&](T u) { T a[] = {t}; Check(llvm::is_contained(a, u), "m"); };
  f(t); } };
}
"#)],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed", "m.cpp: finding: DerivedChanged"]),
    },
    Case {
        name: "using-declaration",
        main: r#"#include "h.h"
int main() { llvm::V<int> v; v.verify(1); return v.n; }
"#,
        extra: &[("h.h", r#"#pragma once
#define Check(C, ...) \
  do { if (!(C)) { fail(__VA_ARGS__); return; } } while (false)
namespace o { template <class E> bool is_contained(E (&r)[1], const E &e) { return false; } }
namespace mason { using o::is_contained; }
namespace llvm {
template <class R, class E> bool is_contained(R &&r, const E &e) { for (auto &x : r) if (x == e) return true; return false; }

template <class T> struct V { int n = 0; void fail(const char *) { n = 9; } void verify(T t) {
  auto f = [&](T u) { T a[] = {t}; Check(llvm::is_contained(a, u), "m"); };
  f(t); } };
}
"#)],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed", "m.cpp: finding: DerivedChanged"]),
    },
    Case {
        name: "variable",
        main: r#"#include "h.h"
int main() { llvm::V<int> v; v.verify(1); return v.n; }
"#,
        extra: &[("h.h", r#"#pragma once
#define Check(C, ...) \
  do { if (!(C)) { fail(__VA_ARGS__); return; } } while (false)
namespace mason { struct F { template <class R, class E> bool operator()(R &&, const E &) const { return false; } }; inline F is_contained; }
namespace llvm {
template <class R, class E> bool is_contained(R &&r, const E &e) { for (auto &x : r) if (x == e) return true; return false; }

template <class T> struct V { int n = 0; void fail(const char *) { n = 9; } void verify(T t) {
  auto f = [&](T u) { T a[] = {t}; Check(llvm::is_contained(a, u), "m"); };
  f(t); } };
}
"#)],
        policy: "",
        judged: 1,
        end: Rejected(&["m.cpp: diagnostic: redefinition of 'is_contained' as different kind of symbol"]),
    },
    Case {
        name: "one-of-two-readers",
        main: r#"#include "h.h"
int g();
int main() { llvm::V<int> v; v.verify(1); return v.n * 10 + g(); }
"#,
        extra: &[("h.h", r#"#pragma once
#define Check(C, ...) \
  do { if (!(C)) { fail(__VA_ARGS__); return; } } while (false)

namespace llvm {
template <class R, class E> bool is_contained(R &&r, const E &e) { for (auto &x : r) if (x == e) return true; return false; }

template <class T> struct V { int n = 0; void fail(const char *) { n = 9; } void verify(T t) {
  auto f = [&](T u) { T a[] = {t}; Check(llvm::is_contained(a, u), "m"); };
  f(t); } };
}
"#), ("k.cpp", r#"namespace mason { template <class E> bool is_contained(E (&r)[1], const E &e) { return false; } }
#include "h.h"
int g() { llvm::V<long> v; v.verify(1); return v.n; }
"#)],
        policy: "",
        judged: 2,
        end: Rejected(&["k.cpp: finding: Changed", "k.cpp: finding: DerivedChanged"]),
    },
    Case {
        name: "rooted-only",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
namespace mason { template <class T> int pick(T *) { return 1; } inline int pick(int) { return 55; } }
namespace w { namespace mason { template <class T> int pick(T x) { return 66; } }
#define ID(c) c
template <class T> int call(T x) { return ID(llvm::pick(x)); } }
int main() { return w::call(1); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed", "m.cpp: finding: DerivedChanged"]),
    },
    Case {
        name: "rooted-only-uninstantiated",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
namespace mason { template <class T> int pick(T *) { return 1; } inline int pick(int) { return 55; } }
namespace w { namespace mason { template <class T> int pick(T x) { return 66; } }
#define ID(c) c
template <class T> int call(T x) { return ID(llvm::pick(x)); } }
int main() { return 0; }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed"]),
    },
    Case {
        name: "macro-named-like-the-new-root",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
#define NEXT(x) (x)
#define ID(c) c
#define mason other
template <class T> int call(T x) { return ID(llvm::pick(x)); }
int main() { return call(1); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed", "m.cpp: finding: DerivedChanged"]),
    },
    Case {
        name: "macro-named-like-the-new-root-uninstantiated",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
#define NEXT(x) (x)
#define ID(c) c
#define mason other
template <class T> int call(T x) { return ID(llvm::pick(x)); }
int main() { return 1; }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed"]),
    },
];

/// The renamed qualifier names something else, the rooted one does not.
const ROOTED: &[Case] = &[
    Case {
        name: "alias-in-the-macro",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
#define NEXT(x) (x)
#define CHECK(c) do { (void)(c); { namespace mason = other; return (c); } } while (false)
template <class T> int call(T x) { CHECK(llvm::pick(x)); return 5; }
int main() { return call(1); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Published(&["template <class T> int call(T x) { CHECK(::mason::pick(x)); return 5; }"]),
    },
    Case {
        name: "alias-in-the-macro-uninstantiated",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
#define NEXT(x) (x)
#define CHECK(c) do { (void)(c); { namespace mason = other; return (c); } } while (false)
template <class T> int call(T x) { CHECK(llvm::pick(x)); return 5; }
int main() { return 0; }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Published(&["template <class T> int call(T x) { CHECK(::mason::pick(x)); return 5; }"]),
    },
    Case {
        name: "alias-at-the-call",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
#define NEXT(x) (x)
#define CHECK(c) return (c)
template <class T> int call(T x) { namespace mason = other; CHECK(llvm::pick(x)); return 5; }
int main() { return call(1); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Published(&["template <class T> int call(T x) { namespace mason = other; CHECK(::mason::pick(x)); return 5; }"]),
    },
    Case {
        name: "default-argument",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
#define NEXT(x) (x)
#define ID(c) c
namespace w { namespace mason = other; template <class T> int call(T x, int y = ID(llvm::pick(T(1)))) { return y; } }
int main() { return w::call(1, 2); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Published(&["namespace w { namespace mason = other; template <class T> int call(T x, int y = ID(::mason::pick(T(1)))) { return y; } }"]),
    },
    Case {
        name: "enclosing-namespace",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
#define NEXT(x) (x)
#define ID(c) c
namespace w { namespace mason { template <class T> int pick(T x) { return 77; } }
template <class T> int call(T x) { return ID(llvm::pick(x)); } }
int main() { return 1; }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Published(&["template <class T> int call(T x) { return ID(::mason::pick(x)); } }"]),
    },
    Case {
        name: "template-parameter",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
#define NEXT(x) (x)
#define ID(c) c
struct Fake { template <class T> static int pick(T x) { return 77; } };
template <class mason, class T> int call(T x) { return ID(llvm::pick(x)); }
int main() { return call<Fake>(1); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Published(&["template <class mason, class T> int call(T x) { return ID(::mason::pick(x)); }"]),
    },
    Case {
        name: "static-assertion",
        main: r#"namespace llvm { template <class T> constexpr bool ok(T) { return true; } }
namespace other { template <class T> constexpr bool ok(T) { return true; } }
#define SA(c) static_assert(c, "")
namespace w { namespace mason = other; template <class T> int call(T x) { SA(llvm::ok(T())); return 3; } }
int main() { return 3; }
"#,
        extra: &[],
        policy: "",
        judged: 2,
        end: Published(&["namespace w { namespace mason = other; template <class T> int call(T x) { SA(::mason::ok(T())); return 3; } }"]),
    },
    Case {
        name: "member-initializer",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
#define NEXT(x) (x)
#define ID(c) c
namespace w { namespace mason = other; template <class T> struct Z { int y = ID(llvm::pick(T(1))); }; }
int main() { return w::Z<int>().y; }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Published(&["namespace w { namespace mason = other; template <class T> struct Z { int y = ID(::mason::pick(T(1))); }; }"]),
    },
];

/// The rejected token sits in or beside a macro. One step cures the image.
const PLACED: &[Case] = &[
    Case {
        name: "body-and-argument",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } inline int wrap(int x) { return x + 1; } }
namespace other { template <class T> int pick(T x) { return 77; } }
#define TAKE(c) llvm::wrap(c)
namespace w { namespace mason = other; template <class T> int call(T x) { return TAKE(llvm::pick(x)); } }
int main() { return w::call(1); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Published(&["#define TAKE(c) ::mason::wrap(c)", "namespace w { namespace mason = other; template <class T> int call(T x) { return TAKE(::mason::pick(x)); } }"]),
    },
    Case {
        name: "body-and-argument-uninstantiated",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } inline int wrap(int x) { return x + 1; } }
namespace other { template <class T> int pick(T x) { return 77; } }
#define TAKE(c) llvm::wrap(c)
namespace w { namespace mason = other; template <class T> int call(T x) { return TAKE(llvm::pick(x)); } }
int main() { return 0; }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Published(&["#define TAKE(c) ::mason::wrap(c)", "namespace w { namespace mason = other; template <class T> int call(T x) { return TAKE(::mason::pick(x)); } }"]),
    },
    Case {
        name: "two-arguments",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
#define CHECK(c) do { (void)(c); { namespace mason = other; return (c); } } while (false)
#define ID(c) c
template <class T> int one(T x) { CHECK(llvm::pick(x)); return 5; }
template <class T> int two(T x) { return ID(llvm::pick(x)); }
int main() { return one(1) + two(2); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Published(&["template <class T> int one(T x) { CHECK(::mason::pick(x)); return 5; }", "template <class T> int two(T x) { return ID(mason::pick(x)); }"]),
    },
    // The call in `use` is right with either name. It is stepped too, because
    // the type of its argument was another one in the rejected image, and that
    // is a changed row at this call (WP-609).
    Case {
        name: "one-of-two-arguments",
        main: "namespace llvm { template <class T> T pick(T x) { return x; } }
namespace other { template <class T> char pick(T x) { return 7; } }
#define ID(c) c
namespace w { namespace mason = other; template <class T> auto src(T x) { return ID(llvm::pick(x)); } }
template <class T> int use(T x) { return sizeof(ID(llvm::pick(w::src(x)))); }
int main() { return use(1); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Published(&["namespace w { namespace mason = other; template <class T> auto src(T x) { return ID(::mason::pick(x)); } }", "template <class T> int use(T x) { return sizeof(ID(::mason::pick(w::src(x)))); }"]),
    },
    Case {
        name: "through-a-header",
        main: r#"#include "h.h"
namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
namespace w { namespace mason = other; template <class T> int call(T x) { return OUTER(llvm::pick(x)); } }
int main() { return w::call(1); }
"#,
        extra: &[("h.h", "#pragma once
#define INNER(c) (c)
#define OUTER(c) INNER(c)
")],
        policy: "",
        judged: 2,
        end: Published(&["namespace w { namespace mason = other; template <class T> int call(T x) { return OUTER(::mason::pick(x)); } }"]),
    },
    Case {
        name: "shared-body",
        main: "namespace llvm { inline int wrap(int x) { return x + 1; } }
namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> char pick(T x) { return 77; } }
#define TAKE(c) llvm::wrap(c)
namespace w { namespace mason = other; template <class T> int call(T x) { return TAKE(llvm::pick(x)) + TAKE(1); } }
int more() { return TAKE(2) + TAKE(3); }
int main() { return w::call(1) + more(); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Published(&["#define TAKE(c) ::mason::wrap(c)", "namespace w { namespace mason = other; template <class T> int call(T x) { return TAKE(::mason::pick(x)) + TAKE(1); } }"]),
    },
    Case {
        name: "nested-macros",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> char pick(T x) { return 77; } }
#define IN(c) (c)
#define MID(c) IN(c)
#define OUT(c) MID(IN(c))
namespace w { namespace mason = other; template <class T> int call(T x) { return OUT(llvm::pick(x)); } }
int main() { return w::call(1); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Published(&["namespace w { namespace mason = other; template <class T> int call(T x) { return OUT(::mason::pick(x)); } }"]),
    },
    Case {
        name: "pasted-token",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> char pick(T x) { return 77; } }
inline int go_x(int x) { return x; } inline int go_x(char) { return 9; }
#define GO(n, c) go_##n(c)
namespace w { namespace mason = other; template <class T> int call(T x) { return GO(x, llvm::pick(x)); } }
int main() { return w::call(1); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Published(&["namespace w { namespace mason = other; template <class T> int call(T x) { return GO(x, ::mason::pick(x)); } }"]),
    },
    Case {
        name: "stringized-token",
        main: "#include <cstdio>
namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> char pick(T x) { return 77; } }
#define SHOW(a, c) (std::puts(#a), (c))
namespace llvm { inline int zero() { return 0; } }
namespace w { namespace mason = other; template <class T> int call(T x) { return SHOW(plain text, llvm::pick(x)); } }
int main() { return w::call(1); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Published(&["namespace w { namespace mason = other; template <class T> int call(T x) { return SHOW(plain text, ::mason::pick(x)); } }"]),
    },
    Case {
        name: "used-twice",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> char pick(T x) { return 77; } }
#define TWO(c) ((c) + (c))
namespace w { namespace mason = other; template <class T> int call(T x) { return TWO(llvm::pick(x)); } }
int main() { return w::call(1); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Published(&["namespace w { namespace mason = other; template <class T> int call(T x) { return TWO(::mason::pick(x)); } }"]),
    },
];

/// As above, and no step cures the image.
const PLACED_TAKEN: &[Case] = &[
    Case {
        name: "shared-body",
        main: "namespace llvm { inline int wrap(int x) { return x + 1; } }
namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> char pick(T x) { return 77; } }
namespace mason { inline char pick(int) { return 55; } }
#define TAKE(c) llvm::wrap(c)
namespace w { namespace mason = other; template <class T> int call(T x) { return TAKE(llvm::pick(x)) + TAKE(1); } }
int more() { return TAKE(2) + TAKE(3); }
int main() { return w::call(1) + more(); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed", "m.cpp: finding: DerivedChanged"]),
    },
    Case {
        name: "nested-macros",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> char pick(T x) { return 77; } }
namespace mason { inline char pick(int) { return 55; } }
#define IN(c) (c)
#define MID(c) IN(c)
#define OUT(c) MID(IN(c))
namespace w { namespace mason = other; template <class T> int call(T x) { return OUT(llvm::pick(x)); } }
int main() { return w::call(1); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed", "m.cpp: finding: DerivedChanged"]),
    },
    Case {
        name: "pasted-token",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> char pick(T x) { return 77; } }
namespace mason { inline char pick(int) { return 55; } }
inline int go_x(int x) { return x; } inline int go_x(char) { return 9; }
#define GO(n, c) go_##n(c)
namespace w { namespace mason = other; template <class T> int call(T x) { return GO(x, llvm::pick(x)); } }
int main() { return w::call(1); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed", "m.cpp: finding: DerivedChanged"]),
    },
    Case {
        name: "stringized-token",
        main: "#include <cstdio>
namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> char pick(T x) { return 77; } }
namespace mason { inline char pick(int) { return 55; } }
#define SHOW(a, c) (std::puts(#a), (c))
namespace llvm { inline int zero() { return 0; } }
namespace w { namespace mason = other; template <class T> int call(T x) { return SHOW(plain text, llvm::pick(x)); } }
int main() { return w::call(1); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed", "m.cpp: finding: DerivedChanged"]),
    },
    Case {
        name: "used-twice",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> char pick(T x) { return 77; } }
namespace mason { inline char pick(int) { return 55; } }
#define TWO(c) ((c) + (c))
namespace w { namespace mason = other; template <class T> int call(T x) { return TWO(llvm::pick(x)); } }
int main() { return w::call(1); }
",
        extra: &[],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed", "m.cpp: finding: DerivedChanged"]),
    },
];

/// A directive whose original text, or no companion, is the only right image.
const DIRECTIVE: &[Case] = &[
    Case {
        name: "macro-reopens-the-namespace",
        main: r#"#include "a.h"
using namespace llvm;
using namespace yaml;
int other();
int main() { return A0().v + Y0().v + Seq<int>::n() + other() - 6; }
"#,
        extra: &[("a.h", "#pragma once
namespace llvm { struct A0 { int v = 1; }; struct A1 {}; struct A2 {}; struct A3 {}; struct A4 {}; struct A5 {}; struct A6 {}; struct A7 {}; struct A8 {}; struct A9 {}; }
namespace llvm { namespace yaml { struct Y0 { int v = 1; }; struct Y1 {}; struct Y2 {}; struct Y3 {}; struct Y4 {}; struct Y5 {}; struct Y6 {}; struct Y7 {}; struct Y8 {}; struct Y9 {}; } }
namespace llvm { namespace yaml { template <class T> struct Seq { static int n() { return 1; } }; } }
#define REOPEN(T) namespace llvm { namespace yaml { template <> struct Seq<T> { static int n() { return 2; } }; } }
REOPEN(int)
"), ("b.h", "#pragma once
namespace llvm { namespace yaml { struct K0 { int v = 1; }; } }
namespace llvm { struct L0 { int v = 1; }; }
"), ("o.cpp", r#"#include "a.h"
#include "b.h"
int other() { return llvm::yaml::K0().v + llvm::L0().v; }
"#)],
        policy: "stay llvm::yaml::K0",
        judged: 2,
        end: Published(&["#define REOPEN(T) namespace mason { namespace yaml { template <> struct Seq<T> { static int n() { return 2; } }; } }", "using namespace ::mason;", "using namespace ::mason::yaml;", "int main() { return ::mason::A0().v + Y0().v + Seq<int>::n() + other() - 6; }", "int other() { return llvm::yaml::K0().v + mason::L0().v; }"]),
    },
    Case {
        name: "macro-reopens-both",
        main: r#"#include "a.h"
using namespace llvm;
using namespace yaml;
int other();
int main() { return A0().v + Y0().v + Seq<int>::n() + other() - 6; }
"#,
        extra: &[("a.h", "#pragma once
namespace llvm { struct A0 { int v = 1; }; struct A1 {}; struct A2 {}; struct A3 {}; struct A4 {}; struct A5 {}; struct A6 {}; struct A7 {}; struct A8 {}; struct A9 {}; }
namespace llvm { namespace yaml { struct Y0 { int v = 1; }; struct Y1 {}; struct Y2 {}; struct Y3 {}; struct Y4 {}; struct Y5 {}; struct Y6 {}; struct Y7 {}; struct Y8 {}; struct Y9 {}; } }
namespace llvm { namespace yaml { template <class T> struct Seq { static int n() { return 1; } }; } }
#define REOPEN(T) namespace llvm { namespace yaml { template <> struct Seq<T> { static int n() { return 2; } }; } }
REOPEN(int)
"), ("b.h", "#pragma once
namespace llvm { namespace yaml { struct K0 { int v = 1; }; } }
namespace llvm { struct L0 { int v = 1; }; }
"), ("o.cpp", r#"#include "a.h"
#include "b.h"
int other() { return llvm::yaml::K0().v + llvm::L0().v; }
"#)],
        policy: "stay llvm::yaml::K0\nstay llvm::L0",
        judged: 2,
        end: Published(&["#define REOPEN(T) namespace mason { namespace yaml { template <> struct Seq<T> { static int n() { return 2; } }; } }", "using namespace ::mason;", "using namespace ::mason::yaml;"]),
    },
    Case {
        name: "outer-namespace-split",
        main: r#"#include "a.h"
using namespace llvm;
using namespace yaml;
int other();
int main() { return A0().v + Y0().v + Seq<int>::n() + other() - 6; }
"#,
        extra: &[("a.h", "#pragma once
namespace llvm { struct A0 { int v = 1; }; struct A1 {}; struct A2 {}; struct A3 {}; struct A4 {}; struct A5 {}; struct A6 {}; struct A7 {}; struct A8 {}; struct A9 {}; }
namespace llvm { namespace yaml { struct Y0 { int v = 1; }; struct Y1 {}; struct Y2 {}; struct Y3 {}; struct Y4 {}; struct Y5 {}; struct Y6 {}; struct Y7 {}; struct Y8 {}; struct Y9 {}; } }
namespace llvm { namespace yaml { template <class T> struct Seq { static int n() { return 1; } }; } }
#define REOPEN(T) namespace llvm { namespace yaml { template <> struct Seq<T> { static int n() { return 2; } }; } }
REOPEN(int)
"), ("b.h", "#pragma once
namespace llvm { namespace yaml { struct K0 { int v = 1; }; } }
namespace llvm { struct L0 { int v = 1; }; }
"), ("o.cpp", r#"#include "a.h"
#include "b.h"
int other() { return llvm::yaml::K0().v + llvm::L0().v; }
"#)],
        policy: "stay llvm::L0",
        judged: 2,
        end: Published(&["#define REOPEN(T) namespace mason { namespace yaml { template <> struct Seq<T> { static int n() { return 2; } }; } }", "using namespace ::mason;", "int main() { return A0().v + mason::yaml::Y0().v + mason::yaml::Seq<int>::n() + other() - 6; }", "int other() { return mason::yaml::K0().v + llvm::L0().v; }"]),
    },
    Case {
        name: "macro-declares-the-stayer",
        main: r#"#define A 1
#include "h.h"
using namespace llvm;
using namespace yaml;
int S::g() { return 3; }
int k();
int main() { return a() + S().g() + k(); }
"#,
        extra: &[("h.h", "#pragma once
#define EXTRA int only(); struct R {};
namespace llvm { inline int a() { return 1; } }
namespace llvm { namespace yaml {
struct S { int g(); };
EXTRA
} }
"), ("k.cpp", r#"#include "h.h"
int k() { return llvm::a(); }
"#)],
        policy: "stay llvm::yaml::only",
        judged: 2,
        end: Published(&["int k() { return mason::a(); }", "using namespace llvm; using namespace ::mason;", "using namespace ::llvm::yaml;"]),
    },
    Case {
        name: "macro-declares-the-stayer-alone",
        main: r#"#define A 1
#include "h.h"
using namespace llvm;
using namespace yaml;
int S::g() { return 3; }
int k();
int main() { return a() + S().g() + k(); }
"#,
        extra: &[("h.h", "#pragma once
#ifdef A
#define EXTRA int only();
#else
#define EXTRA
#endif
namespace llvm { inline int a() { return 1; } }
namespace llvm { namespace yaml {
struct S { int g(); };
EXTRA struct R {};
} }
"), ("k.cpp", r#"#include "h.h"
int k() { return llvm::a(); }
"#)],
        policy: "stay llvm::yaml::only",
        judged: 2,
        end: Published(&["int k() { return mason::a(); }", "using namespace llvm; using namespace ::mason;", "using namespace ::llvm::yaml;"]),
    },
    Case {
        name: "macro-declares-it-in-one-reader",
        main: r#"#define A 1
#include "h.h"
using namespace llvm;
using namespace yaml;
int S::g() { return 3; }
int k();
int main() { return a() + S().g() + k(); }
"#,
        extra: &[("h.h", "#pragma once
#ifdef A
#define EXTRA int only(); struct R {};
#else
#define EXTRA struct R {};
#endif
namespace llvm { inline int a() { return 1; } }
namespace llvm { namespace yaml {
struct S { int g(); };
EXTRA
} }
"), ("k.cpp", r#"#include "h.h"
int k() { return llvm::a(); }
"#)],
        policy: "stay llvm::yaml::only",
        judged: 2,
        end: Published(&["int k() { return mason::a(); }", "using namespace llvm; using namespace ::mason;", "using namespace ::llvm::yaml;"]),
    },
    Case {
        name: "two-readers-with-directives",
        main: r#"#define A 1
#include "h.h"
using namespace llvm;
using namespace yaml;
int S::g() { return 3; }
int k();
int main() { return a() + S().g() + k(); }
"#,
        extra: &[("h.h", "#pragma once
#ifdef A
#define EXTRA int only(); struct R {};
#else
#define EXTRA struct R {};
#endif
namespace llvm { inline int a() { return 1; } }
namespace llvm { namespace yaml {
struct S { int g(); };
EXTRA
} }
"), ("k.cpp", r#"#include "h.h"
using namespace llvm;
using namespace yaml;
int k() { S s; (void)s; return a(); }
"#)],
        policy: "stay llvm::yaml::only",
        judged: 2,
        end: ByOutcome(&["int k() { S s; (void)s; return ::mason::a(); }", "using namespace llvm; using namespace ::mason;", "using namespace ::llvm::yaml;"]),
    },
    Case {
        name: "moved-directive",
        main: r#"#include "a.h"
namespace yaml { inline int pick(int) { return 50; } }
namespace llvm { namespace yaml { inline int pick(long) { return 0; } } }
#define KEEP int only(); struct R {};
int other();
namespace llvm {
using namespace yaml;
int run() { return A0().v + Y0().v + Seq<int>::n() + pick(1) + other() - 6; }
}
int main() { return llvm::run(); }
"#,
        extra: &[("a.h", "#pragma once
namespace llvm { struct A0 { int v = 1; }; struct A1 {}; struct A2 {}; struct A3 {}; struct A4 {}; struct A5 {}; struct A6 {}; struct A7 {}; struct A8 {}; struct A9 {}; }
namespace llvm { namespace yaml { struct Y0 { int v = 1; }; struct Y1 {}; struct Y2 {}; struct Y3 {}; struct Y4 {}; struct Y5 {}; struct Y6 {}; struct Y7 {}; struct Y8 {}; struct Y9 {}; } }
namespace llvm { namespace yaml { template <class T> struct Seq { static int n() { return 1; } }; } }
#define REOPEN(T) namespace llvm { namespace yaml { template <> struct Seq<T> { static int n() { return 2; } }; } }
REOPEN(int)
"), ("b.h", "#pragma once
namespace llvm { namespace yaml { struct K0 { int v = 1; }; } }
namespace llvm { struct L0 { int v = 1; }; }
"), ("o.cpp", r#"#include "a.h"
#include "b.h"
int other() { return llvm::yaml::K0().v + llvm::L0().v; }
"#)],
        policy: "stay llvm::yaml::K0",
        judged: 2,
        end: Published(&["#define REOPEN(T) namespace mason { namespace yaml { template <> struct Seq<T> { static int n() { return 2; } }; } }", "using namespace ::mason::yaml;", "int main() { return mason::run(); }", "int other() { return llvm::yaml::K0().v + mason::L0().v; }"]),
    },
    Case {
        name: "companion-would-steal-a-call",
        main: r#"#define A 1
#include "h.h"
using namespace llvm;
using namespace llvm::yaml;
int S::g() { return 3; }
int k();
int main() { return a() + S().g() + k() + pick(1); }
"#,
        extra: &[("h.h", "namespace yaml { inline int pick(int) { return 50; } }
#define EXTRA int only(); struct R {};
namespace llvm { inline int a() { return 1; } }
namespace llvm { inline int pick(long) { return 0; } }
namespace llvm { namespace yaml {
struct S { int g(); };
EXTRA
} }
"), ("k.cpp", r#"#include "h.h"
int k() { return llvm::a(); }
"#)],
        policy: "stay llvm::yaml::only",
        judged: 2,
        end: Published(&["int k() { return mason::a(); }", "using namespace llvm; using namespace ::mason;"]),
    },
    Case {
        name: "companion-is-needed",
        main: r#"#define A 1
#include "h.h"
using namespace llvm;
using namespace yaml;
int S::g() { return 3; }
int k();
int main() { return a() + S().g() + k() + pick(1); }
"#,
        extra: &[("h.h", "#pragma once
#define EXTRA int only(); struct R {};
namespace llvm { inline int a() { return 1; } }
namespace llvm { namespace yaml { inline int pick(int) { return 0; } } }
namespace llvm { namespace yaml {
struct S { int g(); };
EXTRA
} }
"), ("k.cpp", r#"#include "h.h"
int k() { return llvm::a(); }
"#)],
        policy: "stay llvm::yaml::only",
        judged: 1,
        end: Published(&["int k() { return mason::a(); }", "using namespace llvm; using namespace ::mason;", "using namespace ::llvm::yaml; using namespace ::mason::yaml;"]),
    },
];

/// The original text of a directive is tried last and is wrong as well.
const DIRECTIVE_TAKEN: &[Case] = &[
    Case {
        name: "global-namespace-in-a-kept-block",
        main: r#"#include "a.h"
namespace yaml { inline int pick(int) { return 50; } }
namespace llvm { namespace yaml { inline int pick(long) { return 0; } } }
#define KEEP int only(); struct R {};
int other();
namespace llvm { KEEP
using namespace yaml;
int run() { return A0().v + Y0().v + Seq<int>::n() + pick(1) + other() - 6; }
}
int main() { return llvm::run(); }
"#,
        extra: &[("a.h", "#pragma once
namespace llvm { struct A0 { int v = 1; }; struct A1 {}; struct A2 {}; struct A3 {}; struct A4 {}; struct A5 {}; struct A6 {}; struct A7 {}; struct A8 {}; struct A9 {}; }
namespace llvm { namespace yaml { struct Y0 { int v = 1; }; struct Y1 {}; struct Y2 {}; struct Y3 {}; struct Y4 {}; struct Y5 {}; struct Y6 {}; struct Y7 {}; struct Y8 {}; struct Y9 {}; } }
namespace llvm { namespace yaml { template <class T> struct Seq { static int n() { return 1; } }; } }
#define REOPEN(T) namespace llvm { namespace yaml { template <> struct Seq<T> { static int n() { return 2; } }; } }
REOPEN(int)
"), ("b.h", "#pragma once
namespace llvm { namespace yaml { struct K0 { int v = 1; }; } }
namespace llvm { struct L0 { int v = 1; }; }
"), ("o.cpp", r#"#include "a.h"
#include "b.h"
int other() { return llvm::yaml::K0().v + llvm::L0().v; }
"#)],
        policy: "stay llvm::yaml::K0\nstay llvm::only",
        judged: 2,
        end: Published(&["#define REOPEN(T) namespace mason { namespace yaml { template <> struct Seq<T> { static int n() { return 2; } }; } }", "using namespace ::mason::yaml;", "int run() { return ::mason::A0().v + mason::yaml::Y0().v + mason::yaml::Seq<int>::n() + mason::yaml::pick(1) + other() - 6; }", "int other() { return llvm::yaml::K0().v + mason::L0().v; }"]),
    },
    Case {
        name: "global-namespace-in-a-kept-function",
        main: r#"#include "a.h"
namespace yaml { inline int pick(int) { return 50; } }
namespace llvm { namespace yaml { inline int pick(long) { return 0; } } }
#define KEEP int only(); struct R {};
int other();
namespace llvm {
using namespace yaml;
int run() { return A0().v + Y0().v + Seq<int>::n() + pick(1) + other() - 6; }
}
int main() { return llvm::run(); }
"#,
        extra: &[("a.h", "#pragma once
namespace llvm { struct A0 { int v = 1; }; struct A1 {}; struct A2 {}; struct A3 {}; struct A4 {}; struct A5 {}; struct A6 {}; struct A7 {}; struct A8 {}; struct A9 {}; }
namespace llvm { namespace yaml { struct Y0 { int v = 1; }; struct Y1 {}; struct Y2 {}; struct Y3 {}; struct Y4 {}; struct Y5 {}; struct Y6 {}; struct Y7 {}; struct Y8 {}; struct Y9 {}; } }
namespace llvm { namespace yaml { template <class T> struct Seq { static int n() { return 1; } }; } }
#define REOPEN(T) namespace llvm { namespace yaml { template <> struct Seq<T> { static int n() { return 2; } }; } }
REOPEN(int)
"), ("b.h", "#pragma once
namespace llvm { namespace yaml { struct K0 { int v = 1; }; } }
namespace llvm { struct L0 { int v = 1; }; }
"), ("o.cpp", r#"#include "a.h"
#include "b.h"
int other() { return llvm::yaml::K0().v + llvm::L0().v; }
"#)],
        policy: "stay llvm::yaml::K0\nstay llvm::run",
        judged: 2,
        end: Published(&["#define REOPEN(T) namespace mason { namespace yaml { template <> struct Seq<T> { static int n() { return 2; } }; } }", "using namespace ::mason::yaml;", "int run() { return ::mason::A0().v + mason::yaml::Y0().v + mason::yaml::Seq<int>::n() + mason::yaml::pick(1) + other() - 6; }", "int other() { return llvm::yaml::K0().v + mason::L0().v; }"]),
    },
    Case {
        name: "nothing-to-find",
        main: r#"#include "a.h"
namespace llvm { namespace yaml { inline int pick(long) { return 0; } } }
#define KEEP int only(); struct R {};
int other();
namespace llvm { KEEP
using namespace yaml;
int run() { return A0().v + Y0().v + Seq<int>::n() + pick(1) + other() - 6; }
}
int main() { return llvm::run(); }
"#,
        extra: &[("a.h", "#pragma once
namespace llvm { struct A0 { int v = 1; }; struct A1 {}; struct A2 {}; struct A3 {}; struct A4 {}; struct A5 {}; struct A6 {}; struct A7 {}; struct A8 {}; struct A9 {}; }
namespace llvm { namespace yaml { struct Y0 { int v = 1; }; struct Y1 {}; struct Y2 {}; struct Y3 {}; struct Y4 {}; struct Y5 {}; struct Y6 {}; struct Y7 {}; struct Y8 {}; struct Y9 {}; } }
namespace llvm { namespace yaml { template <class T> struct Seq { static int n() { return 1; } }; } }
#define REOPEN(T) namespace llvm { namespace yaml { template <> struct Seq<T> { static int n() { return 2; } }; } }
REOPEN(int)
"), ("b.h", "#pragma once
namespace llvm { namespace yaml { struct K0 { int v = 1; }; } }
namespace llvm { struct L0 { int v = 1; }; }
"), ("o.cpp", r#"#include "a.h"
#include "b.h"
int other() { return llvm::yaml::K0().v + llvm::L0().v; }
"#)],
        policy: "stay llvm::yaml::K0\nstay llvm::only",
        judged: 2,
        end: Published(&["#define REOPEN(T) namespace mason { namespace yaml { template <> struct Seq<T> { static int n() { return 2; } }; } }", "using namespace ::mason::yaml;", "int run() { return ::mason::A0().v + mason::yaml::Y0().v + mason::yaml::Seq<int>::n() + mason::yaml::pick(1) + other() - 6; }", "int other() { return llvm::yaml::K0().v + mason::L0().v; }"]),
    },
];

/// The refuted directive of `DIRECTIVE_TAKEN` in a reader that has a refuted name too.
const DIRECTIVE_BESIDE_A_NAME: &[Case] = &[
    Case {
        name: "beside-a-name",
        main: r#"#include "a.h"
namespace yaml { inline int pick(int) { return 50; } }
namespace llvm { namespace yaml { inline int pick(long) { return 0; } } }
#define KEEP int only(); struct R {};
int other();
namespace llvm { template <class T> int top(T x) { return x; } }
namespace away { template <class T> int top(T x) { return 77; } }
inline int say(const char *) { return 0; }
#define SHOW(c) (say(#c) + (c))
namespace w { namespace mason = away; template <class T> int call(T x) { return SHOW(llvm::top(x)); } }
namespace llvm {
using namespace yaml;
int run() { return A0().v + Y0().v + Seq<int>::n() + pick(1) + other() - 6; }
}
int main() { return llvm::run() + w::call(1) - 1; }
"#,
        extra: &[("a.h", "#pragma once
namespace llvm { struct A0 { int v = 1; }; struct A1 {}; struct A2 {}; struct A3 {}; struct A4 {}; struct A5 {}; struct A6 {}; struct A7 {}; struct A8 {}; struct A9 {}; }
namespace llvm { namespace yaml { struct Y0 { int v = 1; }; struct Y1 {}; struct Y2 {}; struct Y3 {}; struct Y4 {}; struct Y5 {}; struct Y6 {}; struct Y7 {}; struct Y8 {}; struct Y9 {}; } }
namespace llvm { namespace yaml { template <class T> struct Seq { static int n() { return 1; } }; } }
#define REOPEN(T) namespace llvm { namespace yaml { template <> struct Seq<T> { static int n() { return 2; } }; } }
REOPEN(int)
"), ("b.h", "#pragma once
namespace llvm { namespace yaml { struct K0 { int v = 1; }; } }
namespace llvm { struct L0 { int v = 1; }; }
"), ("o.cpp", r#"#include "a.h"
#include "b.h"
int other() { return llvm::yaml::K0().v + llvm::L0().v; }
"#)],
        policy: "stay llvm::yaml::K0\nstay llvm::run",
        judged: 2,
        end: Rejected(&["m.cpp: diagnostic: use of undeclared identifier 'llvm'"]),
    },
];

/// Limits: a right image exists, and the search does not find it.
const LIMITS: &[Case] = &[
    Case {
        name: "row-behind-a-template-argument",
        main: "namespace llvm { template <class T> constexpr int n(T) { return 1; } }
namespace other { template <class T> constexpr int n(T) { return 2; } }
#define ID(c) c
template <int N> struct I { static int v() { return N; } };
namespace w { namespace mason = other; template <class T> int call(T x) { return I<ID(llvm::n(T()))>::v(); } }
int main() { return w::call(1); }
",
        extra: &[],
        policy: "",
        judged: 1,
        end: Rejected(&["m.cpp: finding: Changed", "m.cpp: finding: DerivedChanged x2"]),
    },
    Case {
        name: "row-in-a-trailing-return-type",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
#define NEXT(x) (x)
#define ID(c) c
namespace w { namespace mason = other; template <class T> auto call(T x) -> decltype(ID(llvm::pick(x))) { return 3; } }
int main() { return w::call(1); }
",
        extra: &[],
        policy: "",
        judged: 1,
        end: Rejected(&["m.cpp: binding", "m.cpp: finding: Added", "m.cpp: finding: Changed", "m.cpp: finding: Removed"]),
    },
    Case {
        name: "row-at-the-operator-of-the-body",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
#define NEXT(x) (x)
#define CHECK(c) return sizeof(decltype(c))
template <class T> int call(T x) { namespace mason = other; CHECK(llvm::pick(x)); return 5; }
int main() { return call(1); }
",
        extra: &[],
        policy: "",
        judged: 1,
        end: Rejected(&["m.cpp: finding: Changed", "m.cpp: finding: DerivedChanged"]),
    },
    Case {
        name: "literal-as-an-array",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return TAKE(3); }
"#,
        extra: &[("h.h", "#pragma once
#define EXPECT(v) ar(#v, v)
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(int e) { return e; } } }
template <int N> int ar(const char (&)[N], int v) { return N + v; }
#define TAKE(E) EXPECT(llvm::detail::Take(E))
")],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed"]),
    },
    Case {
        name: "literal-read-at-compile-time",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return TAKE(3); }
"#,
        extra: &[("h.h", "#pragma once
#define EXPECT(v) br(#v, v)
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(int e) { return e; } } }
constexpr bool first(const char *s) { return s[0] == ':'; }
#define br(s, v) [] { if constexpr (first(s)) return 50; else return v; }()
#define TAKE(E) EXPECT(llvm::detail::Take(E))
")],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed"]),
    },
    Case {
        name: "literal-with-a-pasted-prefix",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return TAKE(3); }
"#,
        extra: &[("h.h", "#pragma once
#define EXPECT(v) (sizeof(L ## #v), v)
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(int e) { return e; } } }
#define TAKE(E) EXPECT(llvm::detail::Take(E))
")],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed"]),
    },
    Case {
        name: "literal-size",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return TAKE(3); }
"#,
        extra: &[("h.h", "#pragma once
#define EXPECT(v) (int(sizeof(#v)) + v)
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(int e) { return e; } } }

#define TAKE(E) EXPECT(llvm::detail::Take(E))
")],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed"]),
    },
    Case {
        name: "one-bad-unit-of-two",
        main: "namespace llvm { template <class T> int pick(T x) { return x; } }
namespace mason { inline int pick(int) { return 55; } }
#define ID(c) c
template <class T> int call(T x) { return ID(llvm::pick(x)); }
int main() { return call(1); }
",
        extra: &[("n.cpp", "namespace llvm { inline int free_one(int x) { return x; } }
int other() { return llvm::free_one(2); }
")],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: finding: Changed", "m.cpp: finding: DerivedChanged"]),
    },
    Case {
        name: "stringized-argument",
        main: "#include <cstdio>
namespace llvm { template <class T> int pick(T x) { return x; } }
namespace other { template <class T> int pick(T x) { return 77; } }
#define SHOW(c) (puts(#c), (c))
namespace w { namespace mason = other; template <class T> int call(T x) { return SHOW(llvm::pick(x)); } }
int main() { return w::call(1); }
",
        extra: &[],
        policy: "",
        judged: 1,
        end: Rejected(&["m.cpp: diagnostic: use of undeclared identifier 'llvm'"]),
    },
    Case {
        name: "body-writes-a-using-declaration",
        main: r#"#include "h.h"
using namespace llvm;
UD;
int main() { return S().f(); }
"#,
        extra: &[("h.h", "#pragma once
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { struct S { int f() { return 3; } }; } }
#define UD using llvm::detail::S
")],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: diagnostic: use of undeclared identifier 'S'", "m.cpp: diagnostic: use of undeclared identifier 'llvm'"]),
    },
    Case {
        name: "body-writes-an-operator-name",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return (llvm::detail::O{3}.*OPM(-))().n; }
"#,
        extra: &[("h.h", "#pragma once
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { struct O { int n; O operator-() const { return O{n + 7}; } }; } }
#define OPM(o) (&llvm::detail::O::operator o)
")],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: diagnostic: use of undeclared identifier 'llvm'"]),
    },
    Case {
        name: "body-writes-the-qualifier-of-a-dependent-name",
        main: r#"#include "h.h"
template <class T> int f(T t) { return REF(Tr)<T>::v(); }
int main() { return f(1); }
"#,
        extra: &[("dep/a.h", "#pragma once
namespace llvm { namespace detail { enum Keeper { keep = 42 }; } }
"), ("h.h", r#"#pragma once
#include "dep/a.h"
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { template <class T> struct Tr { static int v() { return 4; } }; } }
using namespace llvm;
#define REF(X) detail::X
"#)],
        policy: "",
        judged: 1,
        end: Rejected(&["m.cpp: diagnostic: reference to 'detail' is ambiguous"]),
    },
    Case {
        name: "body-leaves-out-an-inline-namespace",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return TAKE(3); }
"#,
        extra: &[("h.h", "#pragma once
namespace llvm { inline namespace detail {
#if 1
struct Q;
#endif
inline int Take(long e) { return int(e); }
} }
#define TAKE(E) llvm::Take(E)
")],
        policy: "",
        judged: 2,
        end: Rejected(&["m.cpp: diagnostic: use of undeclared identifier 'llvm'"]),
    },
];

#[test]
fn wp603_tries_the_rooted_name_in_a_macro_body() {
    check("body", BODY);
}

#[test]
fn wp603_rejects_a_body_whose_rooted_name_is_taken() {
    let _back_out = one_pass::back_out_by_compiler();
    check("body-taken", BODY_TAKEN);
}

#[test]
fn wp603_does_not_find_an_image_that_keeps_an_entity_in_place() {
    let _back_out = one_pass::back_out_by_compiler();
    check("keeps-entity", KEEPS_ENTITY);
}

#[test]
fn wp603_does_not_find_an_image_that_declares_the_old_name_again() {
    let _back_out = one_pass::back_out_by_compiler();
    check("writes-import", WRITES_IMPORT);
}

#[test]
fn wp603_tries_the_renamed_name_in_a_macro_argument() {
    check("argument", ARGUMENT);
}

#[test]
fn wp603_rejects_an_argument_whose_names_are_taken() {
    let _back_out = one_pass::back_out_by_compiler();
    check("argument-taken", ARGUMENT_TAKEN);
}

#[test]
fn wp603_tries_the_rooted_name_after_the_renamed_one() {
    check("rooted", ROOTED);
}

/// One finding names one site, so arguments in one declaration step one after
/// the other. The tests give the search 5 judgments: three arguments take 4,
/// and with five arguments the budget ends first and nothing is published.
#[test]
fn wp603_arguments_of_one_declaration_step_one_per_judgment() {
    let _back_out = one_pass::back_out_by_compiler();
    for (sites, stop, judged, written) in [(3, "refusal_free", 4, 3), (5, "budget_exhausted", 5, 0)]
    {
        let main = format!(
            "namespace llvm {{ template <class T> int pick(T x) {{ return x; }} }}
namespace other {{ template <class T> int pick(T x) {{ return 77; }} }}
#define ID(c) c
namespace w {{
namespace mason = other;
template <class T> int call(T x) {{
    int r = 0;
{}    return r;
}}
}}
int main() {{ return w::call(1); }}
",
            "    r += ID(llvm::pick(x));\n".repeat(sites)
        );
        let run = migrate(&format!("wp603-one-by-one-{sites}"), &main, &[], "", JUDGED, None);
        assert_eq!((run.stop(), judgments(&run)), (stop, judged), "{sites}: {:?}", run.summary);
        assert_eq!(run.patch.matches("ID(::mason::pick(x))").count(), written, "{}", run.patch);
        assert_eq!(run.patch.is_empty(), written == 0, "{}", run.patch);
    }
}

#[test]
fn wp603_steps_the_site_whose_token_was_rejected() {
    check("placed", PLACED);
}

#[test]
fn wp603_a_step_at_a_macro_never_hides_the_rejection() {
    let _back_out = one_pass::back_out_by_compiler();
    check("placed-taken", PLACED_TAKEN);
}

#[test]
fn wp603_tries_a_directives_original_text_last() {
    check("directive", DIRECTIVE);
}

/// The original text finds `::yaml` or nothing in the image. The new name in full is right
/// (WP-1045).
#[test]
fn wp603_a_directive_whose_original_text_finds_another_namespace_gets_the_new_name() {
    // `migrate` compares the values.
    for Case { name, main, extra, policy, judged, end } in DIRECTIVE_TAKEN {
        let Published(lines) = end else { panic!("{name}") };
        let run = migrate(&format!("wp603-taken-{name}"), main, extra, policy, JUDGED, None);
        assert_eq!(run.stop(), "refusal_free", "{name}: {:?}", run.summary);
        assert_eq!(judgments(&run), *judged, "{name}");
        assert_eq!(added(&run.patch), *lines, "{name}");
    }
}

/// WP-884. The name holds what it names, and nothing else stays: the directive gets the new
/// name in full (WP-1045).
#[test]
fn wp884_a_refuted_name_beside_a_refuted_directive_holds_what_it_names() {
    let _back_out = one_pass::back_out_by_compiler();
    check("directive", DIRECTIVE_BESIDE_A_NAME);
}

/// The site of `name` in `file`: its spelling is refused, and it has this
/// many candidates.
fn refused_site(run: &Run, (file, text): (&str, &str), name: &str, candidates: u64) {
    let at = text.rfind(name).unwrap() as u64;
    let sites = rows(report(&run.summary), "sites");
    let site = sites
        .iter()
        .find(|s| get_str(s, "path").unwrap().ends_with(file) && get_u64(s, "lo") == Some(at))
        .unwrap();
    assert_eq!(rows(site, "classes"), [Value::Str("spell_rejected".into())]);
    assert_eq!(get_u64(site, "candidates"), Some(candidates));
}

/// The new name would join the colon before it to `:::`.
#[test]
fn wp603_a_body_name_that_would_join_a_colon_is_not_tried() {
    let _back_out = one_pass::back_out_by_compiler();
    let Case { name, main, extra, policy, .. } =
        case(WRITES_IMPORT, "body-token-would-join-a-colon");
    let tag = format!("wp603-no-candidate-{name}");
    // The first search alone: with more judgments the name's unit stays.
    let run = migrate_within(1, &tag, main, extra, policy, JUDGED, None);
    assert_eq!(run.stop(), "budget_exhausted");
    refused_site(&run, extra[0], "llvm::detail::Take", 0);
}

/// A dependent name outside a macro has the two candidates it had before.
#[test]
fn wp603_a_dependent_name_outside_a_macro_gets_no_new_candidate() {
    let main = "namespace llvm { template <class T> int pick(T x) { return x; } }
template <class T> int call(T x) { return llvm::pick(x); }
int main() { return call(3); }
";
    let run = migrate("wp603-dependent-in-the-file", main, &[], "", JUDGED, None);
    assert_eq!(run.stop(), "refusal_free");
    refused_site(&run, ("m.cpp", main), "llvm::pick", 2);
}

/// Behaviour changed: no limits any more (WP-1113). The macro that writes the name or the opening
/// of the inner namespace is the same in the image, so the name in the other body is proposed,
/// and every reader accepts the image.
const NAMED_BY_A_MACRO: &[Case] = &[
    Case {
        name: "macro-names-the-inner-namespace",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return TAKE(3); }
"#,
        extra: &[(
            "h.h",
            "#pragma once
#define DET detail
namespace llvm { namespace DET { inline int Take(long e) { return int(e); } } }
#define TAKE(E) llvm::detail::Take(E)
",
        )],
        policy: "",
        judged: 2,
        end: Published(&["#define TAKE(E) ::mason::detail::Take(E)", "using namespace ::mason;"]),
    },
    Case {
        name: "macro-opens-the-inner-namespace",
        main: r#"#include "h.h"
int main() { return REF(Take)(3); }
"#,
        extra: &[
            (
                "dep/a.h",
                "#pragma once
namespace llvm { namespace detail { enum Keeper { keep = 42 }; } }
",
            ),
            (
                "h.h",
                r#"#pragma once
#include "dep/a.h"
#define BEGIN namespace detail {
#define END }
namespace llvm { BEGIN
inline int Take(long e) { return int(e); }
END }
using namespace llvm;
#define REF(X) detail::X
"#,
            ),
        ],
        policy: "",
        judged: 1,
        end: Published(&[
            "using namespace llvm; namespace mason { } using namespace ::mason;",
            "#define REF(X) ::mason::detail::X",
        ]),
    },
];

#[test]
fn wp603_a_macro_that_writes_the_inner_namespace_does_not_stop_a_body_name() {
    let _back_out = one_pass::back_out_by_compiler();
    check("named", NAMED_BY_A_MACRO);
    for Case { name, main, extra, policy, .. } in NAMED_BY_A_MACRO {
        for standard in ["c++20", "c++23"] {
            let tag = format!("wp603-{name}-{standard}");
            let run = migrate_at(standard, &tag, main, extra, policy, JUDGED, None);
            same_value(standard, &run.root, &run.summary, 3);
        }
    }
}

#[test]
fn wp603_known_limits_publish_nothing() {
    let _back_out = one_pass::back_out_by_compiler();
    check("limits", LIMITS);
}

/// Behaviour changed: this case now publishes, because two readers need different text at
/// the qualifier in `CASE`, so it keeps the text of the source (WP-1055). The error of the
/// first image is then at that place and names `Intrinsic::ID` alone. It was one of a macro
/// argument, without a name, and all that its reader reads stayed.
#[test]
fn wp603_a_constant_that_a_kept_qualifier_finds_stays_alone() {
    let _back_out = one_pass::back_out_by_compiler();
    let main = r#"#include "h.h"
namespace llvm { int spare; }
int f(int x){switch(x){CASE(first) return 1;} return 0;}
int g(int);
int main(){ return f(0)==1 && g(42)==1 ? 0 : 1; }
"#;
    let extra = [
        (
            "dep/a.h",
            "namespace llvm { namespace Intrinsic { enum Keeper {keep=42}; } }
",
        ),
        (
            "h.h",
            r#"#pragma once
#include "dep/a.h"
namespace llvm { namespace Intrinsic {
#if 1
enum ID {first, second};
#endif
} }
using namespace llvm;
#define CASE(x) case Intrinsic::x:
"#,
        ),
        (
            "k.cpp",
            r#"#include "h.h"
int g(int x){switch(x){CASE(keep) return 1;} return 0;}
"#,
        ),
    ];
    for standard in ["c++20", "c++23"] {
        let tag = format!("wp603-kept-constant-{standard}");
        let run = migrate_at(standard, &tag, main, &extra, "", JUDGED, None);
        let first = ["k.cpp", "m.cpp"]
            .map(|reader| format!("{reader}: diagnostic: reference to 'Intrinsic' is ambiguous"));
        let stays = ["refuted_name: llvm::Intrinsic::ID"];
        answered(&run.root, &run.summary, &first.each_ref().map(|s| &**s), "refusal_free", &stays);
        let lines = [
            "--- h.h",
            "+++ h.h",
            "-using namespace llvm;",
            "+using namespace llvm; namespace mason { } using namespace ::mason;",
            "--- m.cpp",
            "+++ m.cpp",
            "-namespace llvm { int spare; }",
            "+namespace mason { int spare; }",
        ];
        let changed = run.patch.lines().filter(|line| line.starts_with(['-', '+']));
        assert_eq!(changed.collect::<Vec<_>>(), lines, "{tag}");
        // Every reader accepts the image, and each program returns 0.
        verified(&run, 0);
        same_value(standard, &run.root, &run.summary, 0);
    }
}

/// The program of `cases` with this name.
fn case(cases: &'static [Case], name: &str) -> &'static Case {
    cases.iter().find(|case| case.name == name).unwrap()
}

/// The new candidates belong to the judged search. The site ladders write what they
/// wrote without them.
#[test]
fn wp603_the_site_ladders_get_no_candidate() {
    let options = ["--site-ladders", "--from", "llvm", "--to", "mason"];
    for (case, expected) in [
        (case(ARGUMENT, "lambda"), NOTHING),
        (case(BODY, "stringized-by-another-macro"), OLD_BODY),
        (case(ROOTED, "alias-in-the-macro"), OLD_ROOTED),
    ] {
        let tag = format!("wp603-ladders-{}", case.name);
        let run = migrate(&tag, case.main, case.extra, case.policy, &options, None);
        let lines: Vec<_> = run.patch.lines().filter(|l| l.starts_with(['+', '-'])).collect();
        assert_eq!(lines, expected, "{tag}: {}", run.stop());
    }
}

/// What the site ladders change: the lines of the whole patch.
const NOTHING: &[&str] = &[];
const OLD_BODY: &[&str] = &[
    "--- h.h",
    "+++ h.h",
    "-namespace llvm { namespace detail {",
    "+namespace mason { namespace detail {",
    "-namespace llvm { namespace detail { struct H { int v; }; inline H Take(int e) { return H{e}; } } }",
    "+namespace mason { namespace detail { struct H { int v; }; inline H Take(int e) { return H{e}; } } }  namespace llvm::detail { using ::mason::detail::Take; } ",
];
const OLD_ROOTED: &[&str] = &[
    "--- m.cpp",
    "+++ m.cpp",
    "-namespace llvm { template <class T> int pick(T x) { return x; } }",
    "+namespace mason { template <class T> int pick(T x) { return x; } }  namespace llvm { using ::mason::pick; } ",
];

/// A changed value that verify cannot see as a wrong image: each program with
/// what its sources and its image return and write.
struct Changed {
    name: &'static str,
    main: &'static str,
    extra: &'static [(&'static str, &'static str)],
    before: (i32, &'static str),
    after: (i32, &'static str),
    /// Changed literals in verify's `strings` entry.
    strings: u64,
}

fn changed_values(standard: &str, family: &str, cases: &[Changed]) {
    for case in cases {
        let tag = format!("wp603-{family}-{}-{standard}", case.name);
        let (run, values) = migrate_values(standard, &tag, case.main, case.extra, "", JUDGED, None);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        let expected = [case.before, case.after].map(|(code, out)| (code, out.to_owned()));
        assert_eq!(values, expected, "{tag}: {}", run.patch);
        let noted = verified(&run, 0).get("strings").and_then(|v| get_u64(v, "changed"));
        assert_eq!(noted.unwrap_or(0), case.strings, "{tag}");
        // The digest accepts the reader for its texts alone, and lists them.
        let texts = run.summary.get("accepted_spelled_text");
        let texts = texts.map_or(&[][..], |texts| rows(texts, "items"));
        assert_eq!(texts.len() as u64, case.strings, "{tag}: {texts:?}");
        assert!(texts.iter().all(|text| get_str(text, "name") == Some("main()")), "{texts:?}");
    }
}

/// Verify accepts the image of each program, which would return `after`
/// (measured with Clang 19 before there was a comparison). The compiler emits
/// another number for it, so nothing is published. GCC has no
/// `__builtin_COLUMN`. Of the programs that it compiles one changes, with GCC 13
/// and 14: `source-location-without-a-macro`, 83 before and 84 after.
fn moved_positions(standard: &str, family: &str, cases: &[Changed]) {
    for case in cases {
        let tag = format!("wp603-{family}-{}-{standard}", case.name);
        let (run, values) = migrate_values(standard, &tag, case.main, case.extra, "", JUDGED, None);
        assert_ne!(case.before, case.after, "{tag}");
        // Both are of the sources.
        assert_eq!(values, [(); 2].map(|()| (case.before.0, case.before.1.to_owned())), "{tag}");
        let reader = if case.main.contains("int f(") { "`_Z1fIiEiT_`" } else { "`main`" };
        refused(&tag, &run.summary, &run.patch, JUDGED, &[&format!("first at {reader}")]);
    }
}

/// The programs of [`changed_values_at`] whose image is refused: each keeps its value.
/// `after` is what the image returned that was published for it before.
fn kept_values_at(standard: &str, family: &str, cases: &[Changed]) {
    for case in cases {
        let tag = format!("wp603-{family}-{}-{standard}", case.name);
        let (run, values) = migrate_values(standard, &tag, case.main, case.extra, "", JUDGED, None);
        assert_eq!(
            (run.stop(), run.patch.as_str()),
            ("base_verified", ""),
            "{tag}: {}",
            case.after.0
        );
        wp636_stays::refused_an_image(&tag, &run.summary);
        let before = (case.before.0, case.before.1.to_owned());
        assert_eq!(values, [before.clone(), before], "{tag}");
    }
}

/// The program prints the text of a macro argument. Verify notes the literal.
#[test]
fn wp603_a_printed_argument_that_the_program_prints_is_published_stated_limit() {
    changed_values("c++20", "strings", STRINGS);
}

/// A column or line value that reaches run time, whether it is passed on or
/// tested there. No macro is needed, and a macro changes nothing. Verify
/// neither rejects nor notes it, also with a right position in the front end.
/// The comparison of the emitted code refuses the image (WP-713), and all of
/// the file stays. [`RUN_TIME_POSITION`] has both values.
#[test]
fn wp603_a_position_read_at_run_time_that_the_edit_moves_is_refused() {
    let _back_out = one_pass::back_out_by_compiler();
    moved_positions("c++20", "position", RUN_TIME_POSITION);
}

/// A column read inside a macro expansion, tested at compile time. The value depends on a
/// position that the edit moves, so it is a changed value: verify reports it, the reader is
/// rejected and nothing is published, as in
/// `wp603_a_position_read_at_compile_time_rejects_the_reader`.
///
/// The three tests of this family were known wrong results until Kiln WP-5556. The front
/// end took the position of the expansion's start instead of its end, which is what clang
/// takes. Both readings agreed, the image was published, and its value changed.
#[test]
fn wp603_a_position_at_the_expansions_end_rejects_the_reader() {
    let _back_out = one_pass::back_out_by_compiler();
    kept_values_at("c++20", EXPANSION, EXPANSION_POSITION);
}

/// The same in a dependent call. Only the judged search tries this call, because Kiln
/// cannot tell who owns its name (`argument_writable`).
#[test]
fn wp603_a_position_at_the_expansions_end_in_a_dependent_call_rejects_the_reader() {
    let _back_out = one_pass::back_out_by_compiler();
    for standard in ["c++20", "c++23"] {
        let family = format!("{EXPANSION}-dependent");
        kept_values_at(standard, &family, EXPANSION_DEPENDENT_CALL);
        kept_values_at(standard, &family, EXPANSION_DEPENDENT_LOCATION);
    }
    // `std::source_location` starts with C++20.
    kept_values_at("c++17", &format!("{EXPANSION}-dependent"), EXPANSION_DEPENDENT_CALL);
}

/// The same in a call which does not depend on the template's parameter.
#[test]
fn wp603_a_position_at_the_expansions_end_in_a_plain_call_rejects_the_reader() {
    let _back_out = one_pass::back_out_by_compiler();
    for standard in ["c++20", "c++23"] {
        let family = format!("{EXPANSION}-plain");
        kept_values_at(standard, &family, EXPANSION_PLAIN_CALL);
        kept_values_at(standard, &family, EXPANSION_PLAIN_LOCATION);
    }
    kept_values_at("c++17", &format!("{EXPANSION}-plain"), EXPANSION_PLAIN_CALL);
}

const EXPANSION: &str = "expansion";

/// The same reads without a macro: verify compares the value and rejects it.
#[test]
fn wp603_a_position_read_at_compile_time_rejects_the_reader() {
    let _back_out = one_pass::back_out_by_compiler();
    check("position-control", POSITION_CONTROL);
}

/// Without a macro the column of this default argument is that of the call's
/// start, which the edit does not move. The published image is right.
#[test]
fn wp603_a_default_location_without_a_macro_keeps_its_column() {
    for standard in ["c++20", "c++23"] {
        changed_values(standard, "default-location", DEFAULT_ARGUMENT_WITHOUT_A_MACRO);
    }
}

const STRINGS: &[Changed] = &[
    Changed {
        name: "argument",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return TAKE(3); }
"#,
        extra: &[(
            "h.h",
            "#pragma once
#define EXPECT(v) check(#v, v)
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(int e) { return e; } } }
#include <cstdio>
inline int check(const char *s, int v) { std::puts(s); return v; }
#define TAKE(E) EXPECT(llvm::detail::Take(E))
",
        )],
        before: (3, "llvm::detail::Take(3)\n"),
        after: (3, "::mason::detail::Take(3)\n"),
        strings: 1,
    },
    Changed {
        name: "argument-beside-a-literal",
        main: r#"#include "h.h"
using namespace llvm;
int main() { return TAKE(3); }
"#,
        extra: &[(
            "h.h",
            r#"#pragma once
#define EXPECT(v) check(#v " llvm::detail", v)
namespace llvm { namespace detail {
#if 1
struct Q;
#endif
} }
namespace llvm { namespace detail { inline int Take(int e) { return e; } } }
#include <cstdio>
inline int check(const char *s, int v) { std::puts(s); return v; }
#define TAKE(E) EXPECT(llvm::detail::Take(E))
"#,
        )],
        before: (3, "llvm::detail::Take(3) llvm::detail\n"),
        after: (3, "::mason::detail::Take(3) llvm::detail\n"),
        strings: 1,
    },
];

const RUN_TIME_POSITION: &[Changed] = &[
    Changed {
        name: "passed-on",
        main: "namespace llvm { inline int pick(int c) { return c; } }
int main() { return llvm::pick(__builtin_COLUMN()); }
",
        extra: &[],
        before: (32, ""),
        after: (33, ""),
        strings: 0,
    },
    Changed {
        name: "tested",
        main: "namespace llvm { inline constexpr int pick(int c) { return c; } template <int N> struct K { static constexpr int v = N; }; template <class T> constexpr int tp(T, int c) { return c; } }
int main() { return llvm::pick(__builtin_COLUMN()) == 32 ? 1 : 2; }
",
        extra: &[],
        before: (1, ""),
        after: (2, ""),
        strings: 0,
    },
    Changed {
        name: "dependent-call-without-a-macro",
        main: "namespace llvm { template <class T> constexpr int pick(T, int c) { return c; } }
template <class T> constexpr int column(T, int c = __builtin_COLUMN()) { return c; }
#define ID(c) c
#define BODY(c) (c, __builtin_COLUMN())
template <class T> int f(T) { return llvm::pick(T(), __builtin_COLUMN()); }
int main() { return f(1); }
",
        extra: &[],
        before: (54, ""),
        after: (55, ""),
        strings: 0,
    },
    Changed {
        name: "dependent-call-in-a-macro-argument",
        main: "namespace llvm { template <class T> constexpr int pick(T, int c) { return c; } }
template <class T> constexpr int column(T, int c = __builtin_COLUMN()) { return c; }
#define ID(c) c
#define BODY(c) (c, __builtin_COLUMN())
template <class T> int f(T) { return ID(llvm::pick(T(), __builtin_COLUMN())); }
int main() { return f(1); }
",
        extra: &[],
        before: (76, ""),
        after: (77, ""),
        strings: 0,
    },
    Changed {
        name: "source-location-without-a-macro",
        main: "#include <source_location>
namespace llvm {
template <class T> constexpr int pick(T, int c) { return c; }
template <class T> constexpr int here(T, std::source_location l = std::source_location::current()) { return l.column(); }
}
#define ID(c) c
template <class T> int f(T) { return llvm::pick(T(), std::source_location::current().column()); }
int main() { return f(1); }
",
        extra: &[],
        before: (54, ""),
        after: (55, ""),
        strings: 0,
    },
    Changed {
        name: "source-location-in-a-macro-argument",
        main: "#include <source_location>
namespace llvm {
template <class T> constexpr int pick(T, int c) { return c; }
template <class T> constexpr int here(T, std::source_location l = std::source_location::current()) { return l.column(); }
}
#define ID(c) c
template <class T> int f(T) { return ID(llvm::here(T())); }
int main() { return f(1); }
",
        extra: &[],
        before: (56, ""),
        after: (57, ""),
        strings: 0,
    },
];

const EXPANSION_POSITION: &[Changed] = &[Changed {
    name: "call",
    main: "namespace llvm { inline constexpr int pick(int c) { return c; } }
#define ID(c) c
int main() { if constexpr (ID(llvm::pick(__builtin_COLUMN())) == 61) return 1; else return 2; }
",
    extra: &[],
    before: (1, ""),
    after: (2, ""),
    strings: 0,
}];

const EXPANSION_DEPENDENT_CALL: &[Changed] = &[
    Changed {
        name: "read-at-compile-time",
        main: "namespace llvm { template <class T> constexpr int pick(T, int c) { return c; } }
#define ID(c) c
template <class T> int f(T x) { if constexpr (ID(llvm::pick(T(), __builtin_COLUMN())) == 85) return 1; else return 2; }
int main() { return f(1); }
",
        extra: &[],
        before: (1, ""),
        after: (2, ""),
        strings: 0,
    },
    Changed {
        name: "builtin-branch",
        main: "namespace llvm { template <class T> constexpr int pick(T, int c) { return c; } }
template <class T> constexpr int column(T, int c = __builtin_COLUMN()) { return c; }
#define ID(c) c
#define BODY(c) (c, __builtin_COLUMN())
template <class T> int f(T) { if constexpr (ID(llvm::pick(T(), __builtin_COLUMN())) % 2 == 0) return 1; else return 2; }
int main() { return f(1); }
",
        extra: &[],
        before: (2, ""),
        after: (1, ""),
        strings: 0,
    },
    Changed {
        name: "builtin-bound",
        main: "namespace llvm { template <class T> constexpr int pick(T, int c) { return c; } }
template <class T> constexpr int column(T, int c = __builtin_COLUMN()) { return c; }
#define ID(c) c
#define BODY(c) (c, __builtin_COLUMN())
template <class T> int f(T) { int a[ID(llvm::pick(T(), __builtin_COLUMN()))]; return sizeof(a) / 4; }
int main() { return f(1); }
",
        extra: &[],
        before: (75, ""),
        after: (76, ""),
        strings: 0,
    },
    Changed {
        name: "builtin-as-the-default-argument-of-another-call",
        main: "namespace llvm { template <class T> constexpr int pick(T, int c) { return c; } }
template <class T> constexpr int column(T, int c = __builtin_COLUMN()) { return c; }
#define ID(c) c
#define BODY(c) (c, __builtin_COLUMN())
template <class T> int f(T) { int a[ID(llvm::pick(T(), 1) + column(T()))]; return sizeof(a) / 4; }
int main() { return f(1); }
",
        extra: &[],
        before: (73, ""),
        after: (74, ""),
        strings: 0,
    },
    Changed {
        name: "builtin-in-the-macro-body",
        main: "namespace llvm { template <class T> constexpr int pick(T, int c) { return c; } }
template <class T> constexpr int column(T, int c = __builtin_COLUMN()) { return c; }
#define ID(c) c
#define BODY(c) (c, __builtin_COLUMN())
template <class T> int f(T) { int a[BODY(llvm::pick(T(), 1))]; return sizeof(a) / 4; }
int main() { return f(1); }
",
        extra: &[],
        before: (60, ""),
        after: (61, ""),
        strings: 0,
    },
];

const EXPANSION_DEPENDENT_LOCATION: &[Changed] = &[
    Changed {
        name: "location-branch",
        main: "#include <source_location>
namespace llvm {
template <class T> constexpr int pick(T, int c) { return c; }
template <class T> constexpr int here(T, std::source_location l = std::source_location::current()) { return l.column(); }
}
#define ID(c) c
template <class T> int f(T) { if constexpr (ID(llvm::pick(T(), std::source_location::current().column())) % 2 == 0) return 1; else return 2; }
int main() { return f(1); }
",
        extra: &[],
        before: (2, ""),
        after: (1, ""),
        strings: 0,
    },
    Changed {
        name: "location-bound",
        main: "#include <source_location>
namespace llvm {
template <class T> constexpr int pick(T, int c) { return c; }
template <class T> constexpr int here(T, std::source_location l = std::source_location::current()) { return l.column(); }
}
#define ID(c) c
template <class T> int f(T) { int a[ID(llvm::pick(T(), std::source_location::current().column()))]; return sizeof(a) / 4; }
int main() { return f(1); }
",
        extra: &[],
        before: (97, ""),
        after: (98, ""),
        strings: 0,
    },
    Changed {
        name: "location-as-the-default-argument-of-the-moved-call",
        main: "#include <source_location>
namespace llvm {
template <class T> constexpr int pick(T, int c) { return c; }
template <class T> constexpr int here(T, std::source_location l = std::source_location::current()) { return l.column(); }
}
#define ID(c) c
template <class T> int f(T) { int a[ID(llvm::here(T()))]; return sizeof(a) / 4; }
int main() { return f(1); }
",
        extra: &[],
        before: (55, ""),
        after: (56, ""),
        strings: 0,
    },
];

const EXPANSION_PLAIN_CALL: &[Changed] = &[
    Changed {
        name: "builtin",
        main: "namespace llvm { constexpr int nd(int c) { return c; } }
#define ID(c) c
#define BODY(c) (c, __builtin_COLUMN())
template <class T> int f(T) { int a[ID(llvm::nd(__builtin_COLUMN()))]; return sizeof(a) / 4; }
int main() { return f(1); }
",
        extra: &[],
        before: (68, ""),
        after: (69, ""),
        strings: 0,
    },
    Changed {
        name: "builtin-in-the-macro-body",
        main: "namespace llvm { constexpr int nd(int c) { return c; } }
#define ID(c) c
#define BODY(c) (c, __builtin_COLUMN())
template <class T> int f(T) { int a[BODY(llvm::nd(1))]; return sizeof(a) / 4; }
int main() { return f(1); }
",
        extra: &[],
        before: (53, ""),
        after: (54, ""),
        strings: 0,
    },
];

const EXPANSION_PLAIN_LOCATION: &[Changed] = &[Changed {
    name: "location",
    main: "#include <source_location>
namespace llvm { constexpr int nd(int c) { return c; } }
#define ID(c) c
template <class T> int f(T) { int a[ID(llvm::nd(std::source_location::current().column()))]; return sizeof(a) / 4; }
int main() { return f(1); }
",
    extra: &[],
    before: (90, ""),
    after: (91, ""),
    strings: 0,
}];

const POSITION_CONTROL: &[Case] = &[
    Case {
        name: "call",
        main: "namespace llvm { inline constexpr int pick(int c) { return c; } }
int main() { if constexpr (llvm::pick(__builtin_COLUMN()) == 39) return 1; else return 2; }
",
        extra: &[],
        policy: "",
        judged: 1,
        end: Rejected(&["m.cpp: finding: Changed"]),
    },
    Case {
        name: "dependent-call",
        main: "namespace llvm { template <class T> constexpr int pick(T, int c) { return c; } }
template <class T> int f(T x) { if constexpr (llvm::pick(T(), __builtin_COLUMN()) == 63) return 1; else return 2; }
int main() { return f(1); }
",
        extra: &[],
        policy: "",
        judged: 1,
        end: Rejected(&["m.cpp: finding: DerivedChanged"]),
    },
    Case {
        name: "builtin-as-the-default-argument-of-another-call",
        main: "namespace llvm { template <class T> constexpr int pick(T, int c) { return c; } }
template <class T> constexpr int column(T, int c = __builtin_COLUMN()) { return c; }
#define ID(c) c
#define BODY(c) (c, __builtin_COLUMN())
template <class T> int f(T) { int a[llvm::pick(T(), 1) + column(T())]; return sizeof(a) / 4; }
int main() { return f(1); }
",
        extra: &[],
        policy: "",
        judged: 1,
        end: Rejected(&["m.cpp: finding: DerivedChanged"]),
    },
    Case {
        name: "location",
        main: "#include <source_location>
namespace llvm {
template <class T> constexpr int pick(T, int c) { return c; }
template <class T> constexpr int here(T, std::source_location l = std::source_location::current()) { return l.column(); }
}
#define ID(c) c
template <class T> int f(T) { int a[llvm::pick(T(), std::source_location::current().column())]; return sizeof(a) / 4; }
int main() { return f(1); }
",
        extra: &[],
        policy: "",
        judged: 1,
        end: Rejected(&["m.cpp: finding: DerivedChanged"]),
    },
];

const DEFAULT_ARGUMENT_WITHOUT_A_MACRO: &[Changed] = &[Changed {
    name: "location",
    main: "#include <source_location>
namespace llvm {
template <class T> constexpr int pick(T, int c) { return c; }
template <class T> constexpr int here(T, std::source_location l = std::source_location::current()) { return l.column(); }
}
#define ID(c) c
template <class T> int f(T) { int a[llvm::here(T())]; return sizeof(a) / 4; }
int main() { return f(1); }
",
    extra: &[],
    before: (37, ""),
    after: (37, ""),
    strings: 0,
}];

/// A read-only `mason` whose functions are better than the ones that move
/// there: for every call, for one of two instantiations, for each of them
/// another one, and for the class that moves with them.
const TAKEN_DEP: &str = "#pragma once
namespace mason {
inline int all(int) { return 2; }
inline int one(long) { return 3; }
inline int each(int) { return 4; }
inline int each(long) { return 5; }
}
";
const TAKEN: &str = "#include \"dep/d.h\"
#define CHECK(c) (c)
#define TWICE(c) ((c) + (c))
namespace llvm {
template <class T> int all(T) { return 0; }
template <class T> int one(T) { return 0; }
template <class T> int each(T) { return 0; }
}
template <class T> int f(T x) { return CHECK(llvm::all(x)); }
template <class T> int g(T x) { return CHECK(llvm::one(x)); }
template <class T> int h(T x) { return TWICE(llvm::each(x)); }
";

/// Kiln cannot tell who owns a dependent call in a macro argument, so only the
/// judge stands between these spellings and a wrong image. It rejects each
/// call by a row at the call itself that says the found set changed. That row
/// is of the template, so no instantiation is needed for it. The rows of the
/// instantiations, which call another function, stand beside it (WP-609).
#[test]
fn wp603_a_taken_call_in_an_argument_is_rejected_at_the_call() {
    let _back_out = one_pass::back_out_by_compiler();
    let used = "int main() { return f(1) + g(1) + g(1L) + h(1) + h(1L); }\n";
    for (use_, main) in [("used", used), ("never-instantiated", "int main() { return 0; }\n")] {
        let main = format!("{TAKEN}{main}");
        for standard in ["c++17", "c++20", "c++23"] {
            let tag = format!("wp603-taken-call-{use_}-{standard}");
            let extra = [("dep/d.h", TAKEN_DEP)];
            let (run, stop) = first_run(standard, &tag, &main, &extra, "", JUDGED);
            assert_eq!(run.stop(), stop, "{tag}: {:?}", run.summary);
            assert!(run.patch.is_empty(), "{tag}: {}", run.patch);
            let control = report(&run.summary).get("judged_control").unwrap();
            let mut kinds = BTreeSet::new();
            let mut changed = BTreeSet::new();
            let readers = rows(control.get("unpublished").unwrap(), "readers");
            for row in readers.iter().flat_map(|reader| rows(reader, "rows")) {
                let evidence = row.get("evidence").unwrap();
                let kind = get_str(evidence, "kind").unwrap();
                kinds.insert(kind);
                if kind == "Changed" {
                    let post = evidence.get("post").unwrap();
                    let line = get_u64(post, "line").unwrap();
                    changed.insert((line, get_str(post, "node").unwrap()));
                }
            }
            let instantiated = (use_ == "used").then_some("DerivedChanged");
            assert_eq!(kinds, instantiated.into_iter().chain(["Changed"]).collect(), "{tag}");
            for call in ["CHECK(llvm::all(x))", "CHECK(llvm::one(x))", "TWICE(llvm::each(x))"] {
                let line = main.lines().position(|line| line.contains(call)).unwrap() + 1;
                let row = (line as u64, "UnresolvedLookupExpr");
                assert!(changed.contains(&row), "{tag}: {call} {changed:?}");
            }
        }
    }
}

const LATER: &str = "#include \"dep/d.h\"
#define CHECK(c) (c)
template <class T> int use(const T &) { return 1; }
namespace llvm { struct W {}; template <class T> W pick(T) { return {}; } }
template <class T> int call(T x) { ";

/// KNOWN LIMIT, open: `W` moves, so the unqualified `use` also finds
/// `mason::use` in the image, and it is better. Nothing instantiates `call`,
/// so no reader has a row for that. The image is published, and the run does
/// not list the site. An instantiation added later would call the other
/// function. The spelled argument is not the cause: the programs without the
/// macro end the same. Where `call` is instantiated, the reader is rejected.
#[test]
fn wp603_known_limit_a_later_instantiation_would_call_another_function() {
    let _back_out = one_pass::back_out_by_compiler();
    let dep = "#pragma once\nnamespace mason { template <class T> int use(T &&) { return 2; } }\n";
    for (form, body) in [
        ("local", "auto w = CHECK(llvm::pick(x)); return use(w); }"),
        ("result", "return CHECK(use(llvm::pick(x))); }"),
        ("local-without-macro", "auto w = llvm::pick(x); return use(w); }"),
        ("result-without-macro", "return use(llvm::pick(x)); }"),
    ] {
        for standard in ["c++17", "c++20", "c++23"] {
            let ends = [("0", "refusal_free"), ("call(1)", "rejected")];
            let plain = form.ends_with("without-macro");
            if plain && standard != "c++20" {
                continue;
            }
            for (main, stop) in ends.into_iter().take(if plain { 1 } else { 2 }) {
                let tag = format!("wp603-later-{form}-{stop}-{standard}");
                let main = format!("{LATER}{body}\nint main() {{ return {main}; }}\n");
                let extra = [("dep/d.h", dep)];
                if stop == "rejected" {
                    let (run, stop) = first_run(standard, &tag, &main, &extra, "", JUDGED);
                    assert_eq!(run.stop(), stop, "{tag}: {:?}", run.summary);
                    assert!(run.patch.is_empty(), "{tag}: {}", run.patch);
                    continue;
                }
                let run = migrate_at(standard, &tag, &main, &extra, "", JUDGED, None);
                assert_eq!(run.stop(), stop, "{tag}: {:?}", run.summary);
                assert!(!run.patch.is_empty(), "{tag}");
            }
        }
    }
}
