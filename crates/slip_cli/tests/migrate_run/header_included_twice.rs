//! An unguarded header included twice in one translation unit can give two
//! different semantic readings at one byte offset (for example under different
//! macros or enclosing scopes). Every reader must keep the two inclusions
//! separate: right programs publish safely or refuse with a stated cause,
//! every wrong twin whose value change sits only in the second inclusion is
//! rejected naming only the second inclusion's entity, and two declarations
//! written at one source place receive distinct entity and substitution keys.
use std::collections::{BTreeMap, BTreeSet};

use slip_digest::{Detail, Input, Options, ReadOnly};
use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::written_refs::RefLookup;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::keys::RuleTable;

use super::wp463_ladders::rows;
use super::wp571_split::{Run, migrate_at};
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];
const CONCEPT_STANDARDS: [&str; 2] = ["c++20", "c++23"];
const ENGINE: &[&str] = &["--judged-control"];
const LADDERS_LIMITED: &[&str] = &["--site-ladders"];

#[derive(Clone, Copy)]
struct PublishedCase {
    name: &'static str,
    header: &'static str,
    main: &'static str,
}

#[derive(Clone, Copy)]
struct EngineRefusedCase {
    name: &'static str,
    header: &'static str,
    main: &'static str,
    engine_unverified_reason: &'static str,
    engine_unit_reasons: &'static [&'static str],
    ladders_stop: &'static str,
    ladders_publishes: bool,
    ladders_unit_reasons: &'static [&'static str],
}

#[derive(Clone, Copy)]
struct WrongTwinCase {
    name: &'static str,
    pre_header: &'static str,
    pre_main: &'static str,
    post_header: &'static str,
    post_main: &'static str,
    second_finding: &'static str,
    second_prefix: &'static str,
    first_prefix: &'static str,
}

#[derive(Clone, Copy)]
struct TwoDeclCase {
    name: &'static str,
    files: &'static [(&'static str, &'static str)],
    post_files: &'static [(&'static str, &'static str)],
    main: &'static str,
    expected_subst_units: usize,
    identity_vbo: bool,
    second_finding_substr: &'static str,
    first_finding_substr: &'static str,
}

/// Right programs published by both the judged engine and site ladders.
const PUBLISHED_CASES: &[PublishedCase] = &[
    PublishedCase {
        name: "template-arg-list",
        header: "\
template <class T> struct TAG {
  typename W<typename T::type>::r v;
  int get() const { return v.val; }
};
",
        main: "\
namespace legacy {
struct A { int val = 3; };
struct B { int val = 4; };
template <class X> struct W1 { using r = A; };
template <class X> struct W2 { using r = B; };
struct Holder { using type = int; };
}
#define TAG FirstTag
#define W legacy::W1
#include \"twice.inc\"
#undef TAG
#undef W
#define TAG SecondTag
#define W legacy::W2
#include \"twice.inc\"
#undef TAG
#undef W
int main() { return FirstTag<legacy::Holder>{}.get() + SecondTag<legacy::Holder>{}.get(); }
",
    },
    PublishedCase {
        name: "base-class",
        header: "struct Derived : Base { int get() const { return v; } };\n",
        main: "\
namespace legacy {
struct Base { int v = 3; };
}
namespace ns1 {
using legacy::Base;
#include \"twice.inc\"
}
namespace ns2 {
struct Base { int v = 4; };
#include \"twice.inc\"
}
int main() { return ns1::Derived{}.get() + ns2::Derived{}.get(); }
",
    },
    PublishedCase {
        name: "dependent-call-in-template-arg-list",
        header: "template <class T> struct Box { static constexpr int val = Hold<f(T{})>::v; };\n",
        main: "\
template <int N> struct Hold { static constexpr int v = N; };
namespace legacy {
struct A {};
struct B {};
constexpr int f(A) { return 3; }
constexpr int f(B) { return 4; }
}
namespace ns1 {
using legacy::f;
#include \"twice.inc\"
}
namespace ns2 {
#include \"twice.inc\"
}
int main() { return ns1::Box<legacy::A>::val + ns2::Box<legacy::B>::val; }
",
    },
    PublishedCase {
        name: "alias-template",
        header: "template <class T> using Pick = Wrap<T>;\n",
        main: "\
namespace legacy {
template <class T> struct Wrap { static constexpr int v = 3; };
}
namespace ns1 {
using legacy::Wrap;
#include \"twice.inc\"
}
namespace ns2 {
template <class T> struct Wrap { static constexpr int v = 4; };
#include \"twice.inc\"
}
int main() { return ns1::Pick<int>::v + ns2::Pick<int>::v; }
",
    },
];

/// Right programs that the judged engine does not publish (pinned with exact
/// stop reasons and refusal rows, engine first then site ladders).
const ENGINE_REFUSED_CASES: &[EngineRefusedCase] = &[
    EngineRefusedCase {
        name: "ordinary-vs-adl",
        header: "inline int call(Arg x) { return f(x); }\n",
        main: "\
namespace legacy {
struct Tag {};
inline int f(int) { return 3; }
inline int f(Tag) { return 4; }
}
namespace ns1 {
using Arg = int;
using legacy::f;
#include \"twice.inc\"
}
namespace ns2 {
using Arg = legacy::Tag;
#include \"twice.inc\"
}
int main() { return ns1::call(0) + ns2::call(legacy::Tag{}); }
",
        engine_unverified_reason: "site_refuted",
        engine_unit_reasons: &[],
        ladders_stop: "refusal_free",
        ladders_publishes: true,
        ladders_unit_reasons: &["found_split", "route_unseen"],
    },
    EngineRefusedCase {
        name: "qualified-rebound",
        header: "inline int get() { return legacy::T::v; }\n",
        main: "\
namespace legacy {
struct T { static constexpr int v = 3; };
}
namespace other {
struct T { static constexpr int v = 4; };
}
namespace ns1 {
#include \"twice.inc\"
}
namespace ns2 {
namespace legacy = other;
#include \"twice.inc\"
}
int main() { return ns1::get() + ns2::get(); }
",
        engine_unverified_reason: "mismatch",
        engine_unit_reasons: &["verify_rejected"],
        ladders_stop: "base_verified",
        ladders_publishes: false,
        ladders_unit_reasons: &["verify_rejected"],
    },
    EngineRefusedCase {
        name: "default-argument",
        header: "inline int pick(int x = legacy::def_val()) { return x; }\n",
        main: "\
namespace legacy {
inline int def_val() { return 3; }
}
namespace ns1 {
#include \"twice.inc\"
}
namespace ns2 {
namespace legacy {
inline int def_val() { return 4; }
}
#include \"twice.inc\"
}
int main() { return ns1::pick() + ns2::pick(); }
",
        engine_unverified_reason: "mismatch",
        engine_unit_reasons: &["verify_rejected"],
        ladders_stop: "refusal_free",
        ladders_publishes: true,
        ladders_unit_reasons: &[],
    },
    EngineRefusedCase {
        name: "using-declaration",
        header: "using target::g;\ninline int call() { return g(); }\n",
        main: "\
namespace legacy {
inline int g() { return 3; }
}
namespace other {
inline int g() { return 4; }
}
namespace ns1 {
namespace target = legacy;
#include \"twice.inc\"
}
namespace ns2 {
namespace target = other;
#include \"twice.inc\"
}
int main() { return ns1::call() + ns2::call(); }
",
        engine_unverified_reason: "not_parsed site_blinded",
        engine_unit_reasons: &["verify_rejected"],
        ladders_stop: "base_verified",
        ladders_publishes: false,
        ladders_unit_reasons: &["verify_rejected"],
    },
];

/// Wrong twins for all eight shapes: pre returns 7 (3 + 4), post returns 50
/// (3 + 47) where the first inclusion stays right (3) and only the second
/// inclusion's reading changes (4 -> 47). Every finding in `slip verify`
/// belongs exclusively to the second inclusion.
const WRONG_TWIN_CASES: &[WrongTwinCase] = &[
    WrongTwinCase {
        name: "template-arg-list",
        pre_header: "\
template <class T> struct TAG {
  static constexpr int val = Wrap<typename T::type>::v;
};
",
        pre_main: "\
namespace legacy {
struct A {};
template <class X> struct Wrap { static constexpr int v = 47; };
template <> struct Wrap<A> { static constexpr int v = 3; };
struct HoldA { using type = A; };
}
struct HoldLong { using type = long; };
namespace ns1 {
using legacy::Wrap;
#define TAG FirstTag
#include \"twice.inc\"
#undef TAG
}
namespace ns2 {
template <class X> struct Wrap { static constexpr int v = 4; };
#define TAG SecondTag
#include \"twice.inc\"
#undef TAG
}
int main() { return ns1::FirstTag<legacy::HoldA>::val + ns2::SecondTag<HoldLong>::val; }
",
        post_header: "\
template <class T> struct TAG {
  static constexpr int val = acme::Wrap<typename T::type>::v;
};
",
        post_main: "\
namespace acme {
struct A {};
template <class X> struct Wrap { static constexpr int v = 47; };
template <> struct Wrap<A> { static constexpr int v = 3; };
struct HoldA { using type = A; };
}
struct HoldLong { using type = long; };
namespace ns1 {
using acme::Wrap;
#define TAG FirstTag
#include \"twice.inc\"
#undef TAG
}
namespace ns2 {
template <class X> struct Wrap { static constexpr int v = 4; };
#define TAG SecondTag
#include \"twice.inc\"
#undef TAG
}
int main() { return ns1::FirstTag<acme::HoldA>::val + ns2::SecondTag<HoldLong>::val; }
",
        second_finding: "ns2::SecondTag::val",
        second_prefix: "ns2::",
        first_prefix: "ns1::",
    },
    WrongTwinCase {
        name: "ordinary-vs-adl",
        pre_header: "inline int call(Arg x) { return f(x); }\n",
        pre_main: "\
namespace legacy {
struct A {};
inline int f(A) { return 3; }
inline int f(long) { return 47; }
}
namespace ns1 {
using Arg = legacy::A;
using legacy::f;
#include \"twice.inc\"
}
namespace ns2 {
using Arg = long;
inline int f(long) { return 4; }
#include \"twice.inc\"
}
int main() { return ns1::call(legacy::A{}) + ns2::call(0L); }
",
        post_header: "inline int call(Arg x) { return acme::f(x); }\n",
        post_main: "\
namespace acme {
struct A {};
inline int f(A) { return 3; }
inline int f(long) { return 47; }
}
namespace ns1 {
using Arg = acme::A;
using acme::f;
#include \"twice.inc\"
}
namespace ns2 {
using Arg = long;
inline int f(long) { return 4; }
#include \"twice.inc\"
}
int main() { return ns1::call(acme::A{}) + ns2::call(0L); }
",
        second_finding: "ns2::call(long)",
        second_prefix: "ns2::",
        first_prefix: "ns1::",
    },
    WrongTwinCase {
        name: "qualified-rebound",
        pre_header: "inline int get() { return legacy::T::v; }\n",
        pre_main: "\
namespace legacy {
struct T { static constexpr int v = 3; };
}
namespace other {
struct T { static constexpr int v = 4; };
}
namespace trap {
struct T { static constexpr int v = 47; };
}
namespace ns1 {
#include \"twice.inc\"
}
namespace ns2 {
namespace legacy = other;
namespace acme = trap;
#include \"twice.inc\"
}
int main() { return ns1::get() + ns2::get(); }
",
        post_header: "inline int get() { return acme::T::v; }\n",
        post_main: "\
namespace acme {
struct T { static constexpr int v = 3; };
}
namespace other {
struct T { static constexpr int v = 4; };
}
namespace trap {
struct T { static constexpr int v = 47; };
}
namespace ns1 {
#include \"twice.inc\"
}
namespace ns2 {
namespace legacy = other;
namespace acme = trap;
#include \"twice.inc\"
}
int main() { return ns1::get() + ns2::get(); }
",
        second_finding: "ns2::get()",
        second_prefix: "ns2::",
        first_prefix: "ns1::",
    },
    WrongTwinCase {
        name: "default-argument",
        pre_header: "inline int pick(int x = val(Tag{})) { return x; }\n",
        pre_main: "\
namespace legacy {
struct A {};
inline int val(A) { return 3; }
inline int val(long) { return 47; }
}
namespace ns1 {
using Tag = legacy::A;
using legacy::val;
#include \"twice.inc\"
}
namespace ns2 {
using Tag = long;
inline int val(long) { return 4; }
#include \"twice.inc\"
}
int main() { return ns1::pick() + ns2::pick(); }
",
        post_header: "inline int pick(int x = acme::val(Tag{})) { return x; }\n",
        post_main: "\
namespace acme {
struct A {};
inline int val(A) { return 3; }
inline int val(long) { return 47; }
}
namespace ns1 {
using Tag = acme::A;
using acme::val;
#include \"twice.inc\"
}
namespace ns2 {
using Tag = long;
inline int val(long) { return 4; }
#include \"twice.inc\"
}
int main() { return ns1::pick() + ns2::pick(); }
",
        second_finding: "ns2::pick(int)",
        second_prefix: "ns2::",
        first_prefix: "ns1::",
    },
    WrongTwinCase {
        name: "base-class",
        pre_header: "\
struct Derived : Base<Tag> { int get() const { return v; } };
inline int use_derived() { return Derived{}.get(); }
",
        pre_main: "\
namespace legacy {
struct A {};
template <class T> struct Base { int v = 47; };
template <> struct Base<A> { int v = 3; };
}
namespace ns1 {
using Tag = legacy::A;
using legacy::Base;
#include \"twice.inc\"
}
namespace ns2 {
using Tag = long;
template <class T> struct Base { int v = 4; };
#include \"twice.inc\"
}
int main() { return ns1::use_derived() + ns2::use_derived(); }
",
        post_header: "\
struct Derived : acme::Base<Tag> { int get() const { return v; } };
inline int use_derived() { return Derived{}.get(); }
",
        post_main: "\
namespace acme {
struct A {};
template <class T> struct Base { int v = 47; };
template <> struct Base<A> { int v = 3; };
}
namespace ns1 {
using Tag = acme::A;
using acme::Base;
#include \"twice.inc\"
}
namespace ns2 {
using Tag = long;
template <class T> struct Base { int v = 4; };
#include \"twice.inc\"
}
int main() { return ns1::use_derived() + ns2::use_derived(); }
",
        second_finding: "ns2::Derived",
        second_prefix: "ns2::",
        first_prefix: "ns1::",
    },
    WrongTwinCase {
        name: "dependent-call-in-template-arg-list",
        pre_header: "\
template <class T> struct Box { static constexpr int val = Hold<legacy::f(T{})>::v; };
",
        pre_main: "\
template <int N> struct Hold { static constexpr int v = N; };
namespace legacy {
struct A {};
constexpr int f(A) { return 3; }
}
namespace other {
constexpr int f(long) { return 4; }
}
namespace trap {
constexpr int f(long) { return 47; }
}
namespace ns1 {
#include \"twice.inc\"
}
namespace ns2 {
namespace legacy = other;
namespace acme = trap;
#include \"twice.inc\"
}
int main() { return ns1::Box<legacy::A>::val + ns2::Box<long>::val; }
",
        post_header: "\
template <class T> struct Box { static constexpr int val = Hold<acme::f(T{})>::v; };
",
        post_main: "\
template <int N> struct Hold { static constexpr int v = N; };
namespace acme {
struct A {};
constexpr int f(A) { return 3; }
}
namespace other {
constexpr int f(long) { return 4; }
}
namespace trap {
constexpr int f(long) { return 47; }
}
namespace ns1 {
#include \"twice.inc\"
}
namespace ns2 {
namespace legacy = other;
namespace acme = trap;
#include \"twice.inc\"
}
int main() { return ns1::Box<acme::A>::val + ns2::Box<long>::val; }
",
        second_finding: "ns2::Box<long>::val::<value>",
        second_prefix: "ns2::",
        first_prefix: "ns1::",
    },
    WrongTwinCase {
        name: "alias-template",
        pre_header: "\
template <class T> using Pick = Wrap<T>;
inline int use_pick() { return Pick<Tag>::v; }
",
        pre_main: "\
namespace legacy {
struct A {};
template <class T> struct Wrap { static constexpr int v = 47; };
template <> struct Wrap<A> { static constexpr int v = 3; };
}
namespace ns1 {
using Tag = legacy::A;
using legacy::Wrap;
#include \"twice.inc\"
}
namespace ns2 {
using Tag = long;
template <class T> struct Wrap { static constexpr int v = 4; };
#include \"twice.inc\"
}
int main() { return ns1::use_pick() + ns2::use_pick(); }
",
        post_header: "\
template <class T> using Pick = acme::Wrap<T>;
inline int use_pick() { return Pick<Tag>::v; }
",
        post_main: "\
namespace acme {
struct A {};
template <class T> struct Wrap { static constexpr int v = 47; };
template <> struct Wrap<A> { static constexpr int v = 3; };
}
namespace ns1 {
using Tag = acme::A;
using acme::Wrap;
#include \"twice.inc\"
}
namespace ns2 {
using Tag = long;
template <class T> struct Wrap { static constexpr int v = 4; };
#include \"twice.inc\"
}
int main() { return ns1::use_pick() + ns2::use_pick(); }
",
        second_finding: "ns2::Pick",
        second_prefix: "ns2::",
        first_prefix: "ns1::",
    },
    WrongTwinCase {
        name: "using-declaration",
        pre_header: "using target::g;\ninline int call(Arg x) { return g(x); }\n",
        pre_main: "\
namespace legacy {
struct A {};
inline int g(A) { return 3; }
inline int g(long) { return 47; }
}
namespace other {
inline int g(long) { return 4; }
}
namespace ns1 {
using Arg = legacy::A;
namespace target = legacy;
#include \"twice.inc\"
}
namespace ns2 {
using Arg = long;
namespace target = other;
#include \"twice.inc\"
}
int main() { return ns1::call(legacy::A{}) + ns2::call(0L); }
",
        post_header: "using acme::g;\ninline int call(Arg x) { return g(x); }\n",
        post_main: "\
namespace acme {
struct A {};
inline int g(A) { return 3; }
inline int g(long) { return 47; }
}
namespace other {
inline int g(long) { return 4; }
}
namespace ns1 {
using Arg = acme::A;
namespace target = acme;
#include \"twice.inc\"
}
namespace ns2 {
using Arg = long;
namespace target = other;
#include \"twice.inc\"
}
int main() { return ns1::call(acme::A{}) + ns2::call(0L); }
",
        second_finding: "ns2::call(long)",
        second_prefix: "ns2::",
        first_prefix: "ns1::",
    },
];

/// Two declarations that share a source file/offset (twice-included header,
/// repeated macro expansion, or two same-basename headers in different
/// directories) receive distinct substitution keys with zero digest collisions,
/// and a twin that flips only the second declaration's satisfaction is
/// rejected with `derived_changed` on the second declaration only.
const TWO_DECL_CASES: &[TwoDeclCase] = &[
    TwoDeclCase {
        name: "constrained-overload-in-twice-included-header",
        files: &[
            ("k.h", "template <class T> requires (CLAUSE) int f(T, TAG);\n"),
            (
                "k.cpp",
                "\
struct Y { static constexpr bool v = true, w = true; };
#define CLAUSE T::v
#define TAG int
#include \"k.h\"
#undef CLAUSE
#undef TAG
#define CLAUSE T::w
#define TAG long
#include \"k.h\"
int f(Y, ...);
int i = f(Y(), 1);
int p = f(Y(), 1L);
",
            ),
        ],
        post_files: &[
            ("k.h", "template <class T> requires (CLAUSE) int f(T, TAG);\n"),
            (
                "k.cpp",
                "\
struct Y { static constexpr bool v = true, w = false; };
#define CLAUSE T::v
#define TAG int
#include \"k.h\"
#undef CLAUSE
#undef TAG
#define CLAUSE T::w
#define TAG long
#include \"k.h\"
int f(Y, ...);
int i = f(Y(), 1);
int p = f(Y(), 1L);
",
            ),
        ],
        main: "k.cpp",
        expected_subst_units: 2,
        identity_vbo: false,
        second_finding_substr: "T::w",
        first_finding_substr: "T::v",
    },
    TwoDeclCase {
        name: "macro-emitting-two-overloads",
        files: &[(
            "h.cpp",
            "\
struct Y { static constexpr bool v = true, w = true; };
template <class T> concept C1 = T::v;
template <class T> concept C2 = T::w && sizeof(T) < 100;
#define DEF(PICK, TAG) template <class T> requires PICK<T> auto f(T, TAG t) { return t; }
DEF(C1, int)
DEF(C2, int *)
int *f(Y, ...);
int i = f(Y(), 1);
int *p = f(Y(), &i);
",
        )],
        post_files: &[(
            "h.cpp",
            "\
struct Y { static constexpr bool v = true, w = true; };
template <class T> concept C1 = T::v;
template <class T> concept C2 = !T::w && sizeof(T) < 100;
#define DEF(PICK, TAG) template <class T> requires PICK<T> auto f(T, TAG t) { return t; }
DEF(C1, int)
DEF(C2, int *)
int *f(Y, ...);
int i = f(Y(), 1);
int *p = f(Y(), &i);
",
        )],
        main: "h.cpp",
        expected_subst_units: 4,
        identity_vbo: false,
        second_finding_substr: "C2",
        first_finding_substr: "C1",
    },
    TwoDeclCase {
        name: "same-basename-headers-in-two-directories",
        files: &[
            (
                "d1/s.h",
                "\
template <C1 T> int *begin(T);
template <C1 T> int *end(T);
int use(X t, int) { int n = 0; for (int i : t) n += i; return n; }
",
            ),
            (
                "d2/s.h",
                "\
template <C2 T> int *begin(T);
template <C2 T> int *end(T);
int use(X t, long) { int n = 0; for (int i : t) n += i; return n; }
",
            ),
            (
                "s.cpp",
                "\
struct X { static constexpr bool v = true, w = true; };
template <class T> int *begin(T);
template <class T> int *end(T);
template <class T> concept C1 = T::v;
template <class T> concept C2 = C1<T> && T::w;
#include \"d1/s.h\"
#include \"d2/s.h\"
",
            ),
        ],
        post_files: &[
            (
                "d1/s.h",
                "\
template <C1 T> int *begin(T);
template <C1 T> int *end(T);
int use(X t, int) { int n = 0; for (int i : t) n += i; return n; }
",
            ),
            (
                "d2/s.h",
                "\
template <C2 T> int *begin(T);
template <C2 T> int *end(T);
int use(X t, long) { int n = 0; for (int i : t) n += i; return n; }
",
            ),
            (
                "s.cpp",
                "\
struct X { static constexpr bool v = true, w = true; };
template <class T> int *begin(T);
template <class T> int *end(T);
template <class T> concept C1 = T::v;
template <class T> concept C2 = C1<T> && !T::w;
#include \"d1/s.h\"
#include \"d2/s.h\"
",
            ),
        ],
        main: "s.cpp",
        expected_subst_units: 6,
        identity_vbo: false,
        second_finding_substr: "C2",
        first_finding_substr: "C1",
    },
];

/// Proves the front end records two distinct inclusion locations (`FileId` and
/// `#include` directive offset) at ONE byte offset in `twice.inc`, with
/// differing semantic readings (`entity`, `found`, `found_at_definition`, or
/// lookup kind `how`).
fn assert_frontend_has_two_differing_readings_at_one_offset(
    tag: &str,
    standard: &str,
    header: &str,
    main: &str,
) {
    #[derive(PartialEq, Eq, PartialOrd, Ord, Debug)]
    struct Reading {
        entity: Option<DeclId>,
        found: Option<DeclId>,
        def_set: Vec<DeclId>,
        how: RefLookup,
    }
    let files = [("twice.inc", header), ("m.cpp", main)];
    let snippet = Snippet { files: &files, main: "m.cpp", include: &[""], std: standard };
    let extra = Extra { args: &[], target: None, ..Default::default() };
    let (distinct_at_same_offset, errors) = parse_with_tables(&snippet, &extra, |p| {
        let mut by_offset: BTreeMap<(usize, u32), Vec<(_, u32, Reading)>> = BTreeMap::new();
        for (id, row) in p.ast.written_refs.iter() {
            let loc = p.sm.expansion_loc(row.range.lo);
            let Some((fid, off)) = p.sm.offset_of(loc) else { continue };
            let Some(path) = p.path(fid) else { continue };
            if !path.ends_with("twice.inc") {
                continue;
            }
            let inc = p.sm.include_loc(loc);
            let Some((_, inc_off)) = p.sm.offset_of(inc) else { continue };
            let def_set = p
                .ast
                .written_refs
                .found_at_definition(id)
                .map(|fs| fs.decls.iter().map(|d| d.decl).collect::<Vec<_>>())
                .unwrap_or_default();
            let reading = Reading { entity: row.entity, found: row.found, def_set, how: row.how };
            by_offset.entry((fid.index(), off)).or_default().push((loc, inc_off, reading));
        }
        let found = by_offset.into_iter().any(|(_, entries)| {
            for (i, (loc1, inc1, r1)) in entries.iter().enumerate() {
                for (loc2, inc2, r2) in &entries[i + 1..] {
                    if loc1 != loc2 && inc1 != inc2 && r1 != r2 {
                        return true;
                    }
                }
            }
            false
        });
        (found, p.errors)
    })
    .expect("snippet parses");
    assert_eq!(errors, 0, "{tag} ({standard}): parse errors");
    assert!(
        distinct_at_same_offset,
        "{tag} ({standard}): expected two distinct Locs/include_locs with differing readings at one byte offset in twice.inc"
    );
}

/// Compiles and runs `dir/m.cpp` with `g++-13` (falling back to `g++` when
/// `g++-13` is absent), asserting the binary exits with `expected`.
fn assert_gcc_exits(tag: &str, standard: &str, dir: &Path, expected: i32) {
    let mut gcc = oracle::find_subject(&["g++-13"]).map_or_else(
        || proc::program("g++"),
        |g| {
            let mut cmd = g.command();
            cmd.env("PATH", std::env::var_os("PATH").unwrap());
            cmd
        },
    );
    let gprog = dir.join("prog_gcc");
    let out = gcc
        .arg(format!("-std={standard}"))
        .arg("-w")
        .arg("-I")
        .arg(dir)
        .arg(dir.join("m.cpp"))
        .arg("-o")
        .arg(&gprog)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{tag} ({standard}) gcc link failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        proc::program(&gprog).status().unwrap().code(),
        Some(expected),
        "{tag} ({standard}) gcc exit"
    );
}

/// Compiles and runs `dir/m.cpp` with Clang and GCC (`g++-13` or `g++`),
/// asserting every binary exits with `expected`.
fn assert_compiled_exits(tag: &str, standard: &str, dir: &Path, expected: i32) {
    let prog = dir.join("prog_clang");
    let mut clang = oracle::oracle().link();
    clang
        .arg(format!("-std={standard}"))
        .arg("-I")
        .arg(dir)
        .arg(dir.join("m.cpp"))
        .arg("-o")
        .arg(&prog);
    let out = clang.output().unwrap();
    assert!(
        out.status.success(),
        "{tag} ({standard}) clang link failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        proc::program(&prog).status().unwrap().code(),
        Some(expected),
        "{tag} ({standard}) clang exit"
    );
    assert_gcc_exits(tag, standard, dir, expected);
}

/// Materializes `run`'s published overlay (`vfs.json`) on top of `run.root/src`
/// and verifies the migrated tree compiles and returns `expected` with GCC
/// (`migrate_at` already builds and runs the overlay with Clang).
fn assert_published_image_exits(tag: &str, standard: &str, run: &Run, expected: i32) {
    if run.patch.is_empty() {
        return;
    }
    let patched = run.root.join("patched");
    fs::create_dir_all(&patched).unwrap();
    for entry in fs::read_dir(run.root.join("src")).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            fs::copy(&path, patched.join(path.file_name().unwrap())).unwrap();
        }
    }
    let vfs = json::parse(&fs::read(run.root.join("vfs.json")).unwrap()).unwrap();
    for dir in rows(&vfs, "roots") {
        for file in rows(dir, "contents") {
            let name = get_str(file, "name").unwrap();
            let blob = get_str(file, "external-contents").unwrap();
            fs::copy(blob, patched.join(name)).unwrap();
        }
    }
    assert_gcc_exits(&format!("{tag}-patched"), standard, &patched, expected);
}

/// Runs `slip plan`, `slip parse`, optional `slip declare`, and `slip verify`
/// on `(pre, post)`, returning `(exit_code, stdout, stderr)`.
fn run_hand_verify(
    root: &Path,
    standard: &str,
    main: &str,
    pre: &Path,
    post: &Path,
    rule_text: Option<&str>,
) -> (i32, String, String) {
    let cdb = write_cdb_standard(pre, oracle::oracle().as_command_word(), &[main], standard);
    let store = root.join("verify-store");
    let mut plan_args = os(&["plan", "--closed-world"]);
    for (k, v) in [("--db", cdb.as_os_str()), ("--store", store.as_os_str())] {
        plan_args.push(k.into());
        plan_args.push(v.into());
    }
    let (rc, out, err) = run_slip_env(&plan_args, None);
    assert_eq!(rc, 0, "plan failed: {out}\n{err}");
    let plan_id = out.lines().next().unwrap().split_whitespace().last().unwrap().to_string();

    let mut parse_args = os(&["parse", "--plan", &plan_id, "-j", "1"]);
    parse_args.push("--store".into());
    parse_args.push(store.as_os_str().into());
    let (rc, out, err) = run_slip_env(&parse_args, None);
    assert_eq!(rc, 0, "parse failed: {out}\n{err}");

    let mut verify_args = os(&["verify", "--plan", &plan_id, "-j", "1", "--findings", "100"]);
    if let Some(rule) = rule_text {
        let rule_path = root.join("rule");
        let decl_path = root.join("declared.decl");
        fs::write(&rule_path, rule).unwrap();
        let mut decl_args = os(&["declare", "--plan", &plan_id]);
        for (k, v) in [
            ("--from", rule_path.as_os_str()),
            ("--out", decl_path.as_os_str()),
            ("--owned", pre.as_os_str()),
            ("--store", store.as_os_str()),
        ] {
            decl_args.push(k.into());
            decl_args.push(v.into());
        }
        let (rc, out, err) = run_slip_env(&decl_args, None);
        assert_eq!(rc, 0, "declare failed: {out}\n{err}");
        verify_args.push("--declared".into());
        verify_args.push(decl_path.into());
    }
    for (k, v) in
        [("--store", store.as_os_str()), ("--root", pre.as_os_str()), ("--post", post.as_os_str())]
    {
        verify_args.push(k.into());
        verify_args.push(v.into());
    }
    run_slip_env(&verify_args, None)
}

/// Extracts `(kind, entity_name)` from every `finding <kind> <hash> observers <n> <name>`
/// line printed by `slip verify`.
fn verify_finding_rows(stdout: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in stdout.lines() {
        let Some(rest) = line.strip_prefix("finding ") else { continue };
        let mut parts = rest.splitn(5, ' ');
        let Some(kind) = parts.next() else { continue };
        let _hash = parts.next();
        let _obs_kw = parts.next();
        let _obs_n = parts.next();
        let Some(name) = parts.next() else { continue };
        out.push((kind.to_string(), name.to_string()));
    }
    out
}

/// Right programs whose twice-included header is safely published by both the
/// judged engine and site ladders across C++17 and C++23.
#[test]
fn a_header_included_twice_keeps_both_inclusions_distinct_when_published() {
    for case in PUBLISHED_CASES {
        for standard in STANDARDS {
            assert_frontend_has_two_differing_readings_at_one_offset(
                case.name,
                standard,
                case.header,
                case.main,
            );
            for (mode_name, options) in [("engine", ENGINE), ("ladders", LADDERS_LIMITED)] {
                let tag = format!("twice-pub-{}-{mode_name}-{standard}", case.name);
                let run = migrate_at(
                    standard,
                    &tag,
                    case.main,
                    &[("twice.inc", case.header)],
                    "",
                    options,
                    None,
                );
                assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
                assert!(!run.patch.is_empty(), "{tag}: expected a published patch");
                assert_eq!(run.code, 7, "{tag}: pre-image exit");
                if mode_name == "engine" {
                    assert_gcc_exits(&format!("{tag}-pre"), standard, &run.root.join("src"), 7);
                }
                assert_published_image_exits(&tag, standard, &run, 7);
            }
        }
    }
}

/// Right programs that the judged engine does not publish (pinned with exact
/// engine stop reason and refusal/unverified row first, then site ladders).
#[test]
fn a_header_included_twice_right_program_not_published_by_engine() {
    for case in ENGINE_REFUSED_CASES {
        for standard in STANDARDS {
            assert_frontend_has_two_differing_readings_at_one_offset(
                case.name,
                standard,
                case.header,
                case.main,
            );
            // Engine row first.
            let eng_tag = format!("twice-rnp-{}-engine-{standard}", case.name);
            let eng = migrate_at(
                standard,
                &eng_tag,
                case.main,
                &[("twice.inc", case.header)],
                "",
                ENGINE,
                None,
            );
            assert_eq!(eng.code, 7, "{eng_tag}");
            assert_gcc_exits(&format!("{eng_tag}-pre"), standard, &eng.root.join("src"), 7);
            assert_eq!((eng.stop(), &*eng.patch), ("rejected", ""), "{eng_tag}: {:?}", eng.summary);
            let [unit] = rows(&eng.summary, "units") else {
                panic!("{eng_tag}: {:?}", eng.summary);
            };
            let unit_reasons: Vec<&str> = rows(unit, "refusal_reasons")
                .iter()
                .map(|v| match v {
                    Value::Str(s) => s.as_str(),
                    other => panic!("{eng_tag}: unexpected refusal reason {other:?}"),
                })
                .collect();
            assert_eq!(unit_reasons, case.engine_unit_reasons, "{eng_tag}");
            let r0 = &rows(&eng.summary, "rounds")[0];
            let jc = r0
                .get("site_ladders")
                .and_then(|v| v.get("judged_control"))
                .expect("judged_control");
            assert_eq!(get_str(jc, "stop"), Some("rejected"), "{eng_tag}: {jc:?}");
            assert_eq!(
                get_str(jc, "forward_stop"),
                Some("nothing_to_propose"),
                "{eng_tag}: {jc:?}"
            );
            let unverified = rows(jc, "unverified");
            assert_eq!(unverified.len(), 1, "{eng_tag}: {jc:?}");
            assert_eq!(
                get_str(&unverified[0], "reasons"),
                Some(case.engine_unverified_reason),
                "{eng_tag}: {jc:?}"
            );

            // Site ladders row second.
            let lad_tag = format!("twice-rnp-{}-ladders-{standard}", case.name);
            let lad = migrate_at(
                standard,
                &lad_tag,
                case.main,
                &[("twice.inc", case.header)],
                "",
                LADDERS_LIMITED,
                None,
            );
            assert_eq!(lad.stop(), case.ladders_stop, "{lad_tag}: {:?}", lad.summary);
            assert_eq!(!lad.patch.is_empty(), case.ladders_publishes, "{lad_tag}: {}", lad.patch);
            let [lunit] = rows(&lad.summary, "units") else {
                panic!("{lad_tag}: {:?}", lad.summary);
            };
            let lad_reasons: Vec<&str> = rows(lunit, "refusal_reasons")
                .iter()
                .map(|v| match v {
                    Value::Str(s) => s.as_str(),
                    other => panic!("{lad_tag}: unexpected refusal reason {other:?}"),
                })
                .collect();
            assert_eq!(lad_reasons, case.ladders_unit_reasons, "{lad_tag}");
            if case.ladders_publishes {
                assert_published_image_exits(&lad_tag, standard, &lad, 7);
            }
        }
    }
}

/// Every wrong twin returns 7 before and 50 after (first inclusion stays 3,
/// only the second inclusion flips 4 -> 47). Neither the judged engine nor
/// site ladders publishes a wrong image, and `slip verify` rejects the hand
/// image with findings naming only the second inclusion's entity.
#[test]
fn a_header_included_twice_rejects_every_second_inclusion_wrong_twin() {
    for case in WRONG_TWIN_CASES {
        for standard in STANDARDS {
            assert_frontend_has_two_differing_readings_at_one_offset(
                case.name,
                standard,
                case.pre_header,
                case.pre_main,
            );
            // 1. Neither engine nor ladders publishes a wrong image.
            for (mode_name, options) in [("engine", ENGINE), ("ladders", LADDERS_LIMITED)] {
                let tag = format!("twice-wrong-{}-{mode_name}-{standard}", case.name);
                let run = migrate_at(
                    standard,
                    &tag,
                    case.pre_main,
                    &[("twice.inc", case.pre_header)],
                    "",
                    options,
                    None,
                );
                assert_eq!(run.code, 7, "{tag}: pre-image exit");
                assert_published_image_exits(&tag, standard, &run, 7);
            }

            // 2. Hand-made wrong image returns 7 pre / 50 post on Clang & GCC,
            //    and `slip verify` rejects naming only the second inclusion.
            let vtag = format!("twice-wrong-verify-{}-{standard}", case.name);
            let root = test_root(&vtag);
            let pre = root.join("pre");
            let post = root.join("post");
            fs::create_dir_all(&pre).unwrap();
            fs::create_dir_all(&post).unwrap();
            fs::write(pre.join("twice.inc"), case.pre_header).unwrap();
            fs::write(pre.join("m.cpp"), case.pre_main).unwrap();
            fs::write(post.join("twice.inc"), case.post_header).unwrap();
            fs::write(post.join("m.cpp"), case.post_main).unwrap();

            assert_compiled_exits(&format!("{vtag}-pre"), standard, &pre, 7);
            assert_compiled_exits(&format!("{vtag}-post"), standard, &post, 50);

            let (rc, stdout, stderr) = run_hand_verify(
                &root,
                standard,
                "m.cpp",
                &pre,
                &post,
                Some("relocate legacy => :: acme\n"),
            );
            assert_ne!(rc, 0, "{vtag}: wrong twin must not verify\n{stdout}\n{stderr}");
            assert!(
                stdout.contains("observer mismatch 1")
                    && stdout.contains("outcome_verdict not_verified"),
                "{vtag}: expected mismatch/not_verified:\n{stdout}"
            );
            let findings = verify_finding_rows(&stdout);
            assert!(!findings.is_empty(), "{vtag}: expected findings:\n{stdout}");
            assert!(
                findings.iter().any(|(_, name)| name == case.second_finding),
                "{vtag}: missing expected second-inclusion finding `{}` in {findings:?}\n{stdout}",
                case.second_finding
            );
            for (kind, name) in &findings {
                assert!(
                    !name.contains(case.first_prefix),
                    "{vtag}: unexpected first-inclusion finding ({kind} {name})\n{stdout}"
                );
                assert!(
                    name.contains(case.second_prefix),
                    "{vtag}: finding must name only the second inclusion ({kind} {name})\n{stdout}"
                );
            }
        }
    }
}

fn digest_subst_summary(case: &TwoDeclCase, standard: &str) -> ((u64, usize), u32) {
    let snippet =
        Snippet { files: case.files, main: case.main, include: &["", "d1", "d2"], std: standard };
    let extra = Extra { args: &[], target: None, ..Default::default() };
    parse_with_tables(&snippet, &extra, |p| {
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let (ast, sm, inclusions) = (p.ast, p.sm, p.inclusions());
        let out = std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(slip_digest::STACK_SIZE)
                .spawn_scoped(scope, || {
                    let input = Input {
                        ast,
                        sm,
                        subject_path: &|file| paths.get(file.index()).cloned().unwrap_or_default(),
                        inclusions: Some(inclusions),
                    };
                    let rules = RuleTable::default();
                    let opts = Options {
                        rules: &rules,
                        read_only: ReadOnly::NO_FILE,
                        existing: &[],
                        existing_local: &[],
                        existing_openings: &[],
                        detail: Detail::All,
                        names: true,
                        rule_use: false,
                        reach_net: false,
                        owned_lists: false,
                        tokens: &[],
                    };
                    slip_digest::digest(&input, &opts)
                })
                .expect("digest thread")
                .join()
                .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
        });
        let collisions =
            out.counters.iter().find(|c| c.name == "digest.collisions").map_or(0, |c| c.value);
        let subst_keys: BTreeSet<Digest> = out
            .names
            .iter()
            .filter(|(_, name)| {
                name.starts_with("satisfaction ")
                    || name.starts_with("deduction ")
                    || name.starts_with("partial match ")
                    || name.starts_with("bindings in ")
            })
            .map(|(k, _)| *k)
            .collect();
        ((collisions, subst_keys.len()), p.errors)
    })
    .expect("snippet parses")
}

/// Two declarations written at one source location (a twice-included header, a
/// repeated macro expansion, or two same-basename headers in different
/// directories) produce zero digest collisions and distinct substitution keys;
/// an identity image is accepted and a twin flipping only the second
/// declaration's satisfaction is rejected with `derived_changed` on the second
/// declaration only.
#[test]
fn a_header_included_twice_or_shared_location_gives_two_overloads_distinct_keys() {
    for case in TWO_DECL_CASES {
        for standard in CONCEPT_STANDARDS {
            let tag = format!("two-decl-{}-{standard}", case.name);
            let ((collisions, subst_keys), errors) = digest_subst_summary(case, standard);
            assert_eq!(errors, 0, "{tag}: parse errors");
            assert_eq!(collisions, 0, "{tag}: expected zero digest collisions");
            assert_eq!(
                subst_keys, case.expected_subst_units,
                "{tag}: expected {} distinct substitution keys",
                case.expected_subst_units
            );

            // Identity image verifies (or vbo when declared) and twin fails
            // with `derived_changed` naming only the second declaration.
            let root = test_root(&tag);
            let pre = root.join("pre");
            let id_post = root.join("id-post");
            let post = root.join("post");
            for (dir, files) in
                [(&pre, case.files), (&id_post, case.files), (&post, case.post_files)]
            {
                for (rel, body) in files {
                    let path = dir.join(rel);
                    fs::create_dir_all(path.parent().unwrap()).unwrap();
                    fs::write(&path, body).unwrap();
                }
            }
            let (id_rc, id_out, id_err) =
                run_hand_verify(&root.join("id"), standard, case.main, &pre, &id_post, None);
            if case.identity_vbo {
                assert!(
                    id_out.contains("mismatch verified_by_outcome 1"),
                    "{tag} identity: {id_out}\n{id_err}"
                );
            } else {
                assert_eq!(id_rc, 0, "{tag} identity: {id_out}\n{id_err}");
                assert!(id_out.contains("observer verified 1"), "{tag} identity: {id_out}");
            }

            let (tw_rc, tw_out, tw_err) =
                run_hand_verify(&root.join("twin"), standard, case.main, &pre, &post, None);
            assert_ne!(tw_rc, 0, "{tag} twin must not verify:\n{tw_out}\n{tw_err}");
            let findings = verify_finding_rows(&tw_out);
            assert!(
                findings.iter().any(|(kind, name)| {
                    kind == "derived_changed" && name.contains(case.second_finding_substr)
                }),
                "{tag} twin: expected derived_changed naming `{}` in {findings:?}\n{tw_out}",
                case.second_finding_substr
            );
            assert!(
                !findings.iter().any(|(kind, name)| {
                    kind == "derived_changed" && name.contains(case.first_finding_substr)
                }),
                "{tag} twin: first declaration must not have derived_changed in {findings:?}\n{tw_out}"
            );
        }
    }
}
