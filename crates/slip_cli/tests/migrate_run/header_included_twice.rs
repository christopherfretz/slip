//! An unguarded header included twice in one translation unit can give two
//! different semantic readings at one byte offset (for example under different
//! macros or enclosing scopes). Every reader keeps the two inclusions separate
//! — except for one known fail-closed loss in `write_directive_edits`
//! (`crates/slip_refactor/src/relocate/requalify/claims.rs`), which keys
//! directive retarget claims by `(file, lo, hi)` and fails the unit's map when
//! a twice-included `using namespace` directive hits the same span twice
//! (pinned below; no wrong image is produced). Right programs otherwise publish
//! safely or refuse with a stated cause, every wrong twin in the core eight
//! shapes whose value change sits only in the second inclusion is rejected
//! naming only the second inclusion's entity, all 26 same-scope and dependent
//! shapes are rejected with their pinned finding rows and run ends, the
//! `array-bound` operand-only twin pins the written-reference ledger as its
//! sole witness alongside three extra operand-only shapes, and two declarations
//! written at one source place receive distinct entity and substitution keys.
use slip_kiln::whole_sets::WholeSets as _;
use std::collections::{BTreeMap, BTreeSet};

use slip_digest::{Detail, Input, Options, ReadOnly};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::keys::RuleTable;

use super::one_pass::by_digest;
use super::wp438_judge::run_configured;
use super::wp463_ladders::rows;
use super::wp636_stays::{answered, first_search};
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];
const CONCEPT_STANDARDS: [&str; 2] = ["c++20", "c++23"];
const ENGINE: &[&str] = &["--judged-control"];
const LADDERS_LIMITED: &[&str] = &["--site-ladders"];
const JUDGE_ROUNDS: &str = "40";

struct Run {
    root: case_scratch::Scratch,
    summary: Value,
    patch: String,
    code: i32,
}

impl Run {
    fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }
}

#[derive(Clone, Copy)]
struct PublishedCase {
    name: &'static str,
    header: &'static str,
    /// Unique substring in `header` whose start byte is the name at issue.
    name_at_issue: &'static str,
    main: &'static str,
}

#[derive(Clone, Copy)]
struct EngineRefusedCase {
    name: &'static str,
    header: &'static str,
    /// Unique substring in `header` whose start byte is the name at issue.
    name_at_issue: &'static str,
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
    /// Unique substring in `pre_header` whose start byte is the name at issue.
    name_at_issue: &'static str,
    pre_main: &'static str,
    post_header: &'static str,
    post_main: &'static str,
    engine_stop: &'static str,
    engine_publishes: bool,
    ladders_stop: &'static str,
    ladders_publishes: bool,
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
    second_finding_substr: &'static str,
    first_finding_substr: &'static str,
}

#[derive(Clone, Copy)]
enum GccSupport {
    Both,
    RejectsPre,
    RejectsBoth,
}

impl GccSupport {
    const fn rejects_pre(self) -> bool {
        matches!(self, Self::RejectsPre | Self::RejectsBoth)
    }

    const fn rejects_post(self) -> bool {
        matches!(self, Self::RejectsBoth)
    }
}

#[derive(Clone, Copy)]
struct SameScopeShape {
    name: &'static str,
    pre_header: &'static str,
    post_header: &'static str,
    main: &'static str,
    /// Replacements applied to `post_main` after renaming `legacy` -> `acme`.
    swap: &'static [(&'static str, &'static str)],
    pre: i32,
    post: i32,
    /// Whether GCC 13 accepts or rejects the pre/post source (e.g., two equal
    /// `Hold<f(T{})>` template-id types where GCC reports `'f' was not
    /// declared in this scope`, even without a header).
    gcc: GccSupport,
    /// Pinned `(kind, entity_name)` finding row emitted by `slip verify` for
    /// the wrong twin (second-inclusion entity, or `main()` for body shapes).
    expected_finding: (&'static str, &'static str),
    engine_stop: &'static str,
    engine_publishes: bool,
    ladders_stop: &'static str,
    ladders_publishes: bool,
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
        name_at_issue: "W<",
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
        name_at_issue: "Base {",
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
        name_at_issue: "f(T{})",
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
        name_at_issue: "Wrap<T>",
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
    PublishedCase {
        name: "using-declaration",
        header: "using target::g;\ninline int call() { return g(); }\n",
        name_at_issue: "g()",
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
    },
];

/// The programs with which the judged engine goes on after its first refusal,
/// with the rows of that refusal, how the run ends and what stays. It ends
/// `base_verified` and publishes nothing if nothing is left that could move.
/// A name has the list of the program before it: `rnp` is [`ENGINE_REFUSED_CASES`].
const ENGINE_GOES_ON: &[(&str, &[&str], &str, &str)] = &[
    (
        "rnp-qualified-rebound",
        CHANGED,
        "base_verified",
        "finding: Changed: all of m.cpp: legacy::T",
    ),
    ("rnp-default-argument", CHANGED, "base_verified", "refuted_name: legacy::def_val()"),
    ("wrong-qualified-rebound", CHANGED, "base_verified", "refuted_name: legacy::T"),
    (
        "wrong-dependent-call-in-template-arg-list",
        &["m.cpp: finding: Changed", "m.cpp: finding: DerivedChanged x4"],
        "refusal_free",
        "refuted_name: legacy::f(legacy::A)",
    ),
    (
        "shape-using-declaration-one-scope",
        &["m.cpp: diagnostic: use of undeclared identifier 'legacy'"],
        "refusal_free",
        "refuted_name: legacy::g(legacy::A)",
    ),
    ("shape-using-directive-one-scope", NO_NAMESPACE, "base_verified", ALL_WITH_G_OF_A),
    (
        "shape-adjacent-directives-second-hidden",
        NO_NAMESPACE,
        "base_verified",
        "diagnostic: expected namespace name: all of m.cpp: legacy::A; legacy::Base; legacy::Base<legacy::A>; legacy::a(); legacy::b(); legacy::c(); \
         legacy::f(legacy::A); legacy::f(long); legacy::g(long)",
    ),
];
const CHANGED: &[&str] = &["m.cpp: finding: Changed"];
const NO_NAMESPACE: &[&str] = &["m.cpp: diagnostic: expected namespace name"];
const ALL_WITH_G_OF_A: &str = "diagnostic: expected namespace name: all of m.cpp: legacy::A; legacy::Base; legacy::Base<legacy::A>; legacy::a(); \
     legacy::b(); legacy::c(); legacy::f(legacy::A); legacy::f(long); legacy::g(legacy::A)";

/// How the run of `program` ends if it is one of [`ENGINE_GOES_ON`]. It is as
/// there.
fn engine_goes_on(program: &str, run: &Run) -> Option<&'static str> {
    let found = ENGINE_GOES_ON.iter().find(|(name, ..)| *name == program);
    let (_, first, stop, stays) = found?;
    answered(&run.root, &run.summary, first, stop, &[stays]);
    Some(stop)
}

/// Only the programs of [`ENGINE_GOES_ON`] end with everything as it is.
fn assert_goes_on(tag: &str, program: &str, run: &Run, stop: &str) {
    match engine_goes_on(program, run) {
        Some(end) => assert_eq!(end, stop, "{tag}"),
        None => assert_ne!(stop, "base_verified", "{tag}"),
    }
}

/// Right programs that the judged engine does not publish (pinned with exact
/// stop reasons and refusal rows, engine first then site ladders).
const ENGINE_REFUSED_CASES: &[EngineRefusedCase] = &[
    EngineRefusedCase {
        name: "ordinary-vs-adl",
        header: "inline int call(Arg x) { return f(x); }\n",
        name_at_issue: "f(x)",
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
        engine_unit_reasons: &["found_split", "route_unseen"],
        ladders_stop: "refusal_free",
        ladders_publishes: true,
        ladders_unit_reasons: &["found_split", "route_unseen"],
    },
    EngineRefusedCase {
        name: "qualified-rebound",
        header: "inline int get() { return legacy::T::v; }\n",
        name_at_issue: "T::v",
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
        name_at_issue: "def_val()",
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
        name_at_issue: "Wrap<",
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
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
        second_finding: "ns2::SecondTag::val",
        second_prefix: "ns2::",
        first_prefix: "ns1::",
    },
    WrongTwinCase {
        name: "ordinary-vs-adl",
        pre_header: "inline int call(Arg x) { return f(x); }\n",
        name_at_issue: "f(x)",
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
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
        second_finding: "ns2::call(long)",
        second_prefix: "ns2::",
        first_prefix: "ns1::",
    },
    WrongTwinCase {
        name: "qualified-rebound",
        pre_header: "inline int get() { return legacy::T::v; }\n",
        name_at_issue: "T::v",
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
        engine_stop: "base_verified",
        engine_publishes: false,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
        second_finding: "ns2::get()",
        second_prefix: "ns2::",
        first_prefix: "ns1::",
    },
    WrongTwinCase {
        name: "default-argument",
        pre_header: "inline int pick(int x = val(Tag{})) { return x; }\n",
        name_at_issue: "val(Tag{})",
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
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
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
        name_at_issue: "Base<Tag>",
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
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
        second_finding: "ns2::Derived",
        second_prefix: "ns2::",
        first_prefix: "ns1::",
    },
    WrongTwinCase {
        name: "dependent-call-in-template-arg-list",
        pre_header: "\
template <class T> struct Box { static constexpr int val = Hold<legacy::f(T{})>::v; };
",
        name_at_issue: "f(T{})",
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
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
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
        name_at_issue: "Wrap<T>",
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
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
        second_finding: "ns2::Pick",
        second_prefix: "ns2::",
        first_prefix: "ns1::",
    },
    WrongTwinCase {
        name: "using-declaration",
        pre_header: "using target::g;\ninline int call(Arg x) { return g(x); }\n",
        name_at_issue: "g(x)",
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
        // The image of the run is right (7). Only the image made by hand is wrong.
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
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
        second_finding_substr: "T::w",
        first_finding_substr: "T::v",
    },
    TwoDeclCase {
        // The conjunct that fails stands last: one behind it would leave the row
        // without an account (`wp802_a_conjunct_behind_…`).
        name: "macro-emitting-two-overloads",
        files: &[(
            "h.cpp",
            "\
struct Y { static constexpr bool v = true, w = true; };
template <class T> concept C1 = T::v;
template <class T> concept C2 = sizeof(T) < 100 && T::w;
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
template <class T> concept C2 = sizeof(T) < 100 && !T::w;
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
        second_finding_substr: "requires C2<T> auto f",
        first_finding_substr: "requires C1<T> auto f",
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
        second_finding_substr: "template <C2> int * begin",
        first_finding_substr: "template <C1> int * begin",
    },
];

const SAME_SCOPE_LIB: &str = "\
namespace legacy {
struct A {};
constexpr int f(A) { return 3; }
constexpr int f(long) { return 7; }
constexpr int a() { return 3; }
constexpr int b() { return 4; }
constexpr int c() { return 7; }
template <class T> struct Base { static constexpr int v = 7; };
template <> struct Base<A> { static constexpr int v = 3; };
}
";
const SAME_SCOPE_LATER: &str = "\
constexpr int f(long) { return 4; }
template <class T> struct Base { static constexpr int v = 4; };
";

macro_rules! same_scope_two {
    ($d1:literal, $d2:literal, $tail:literal) => {
        concat!(
            "namespace u {\nusing legacy::Base;\n",
            $d1,
            "\n#include \"twice.inc\"\n",
            "#undef NAME\n#undef Arg\n#undef V\n}\nnamespace w {\nLATER",
            $d2,
            "\n#include \"twice.inc\"\n#undef NAME\n#undef Arg\n#undef V\n}\n",
            $tail
        )
    };
}

/// Further unguarded-header shapes where both inclusions often write into ONE
/// entity or ONE scope (function body statements, local classes, lambdas,
/// same-scope overloads, unnamed structs, explicit specializations, adjacent
/// directives, and dependent expressions in member/alias/base/return/variable/
/// default/local/direct positions).
const SAME_SCOPE_AND_DEP_SHAPES: &[SameScopeShape] = &[
    SameScopeShape {
        name: "body-statement",
        pre_header: "r = r * 10 + f(x);\n",
        post_header: "r = r * 10 + acme::f(x);\n",
        main: "LATERint main() { int r = 0; { legacy::A x;\n#include \"twice.inc\"\n} { long x = 0;\n#include \"twice.inc\"\n} return r; }\n",
        swap: &[],
        pre: 34,
        post: 37,
        gcc: GccSupport::Both,
        expected_finding: ("changed", "main()"),
        engine_stop: "rejected",
        engine_publishes: false,
        ladders_stop: "base_verified",
        ladders_publishes: false,
    },
    SameScopeShape {
        name: "body-swap",
        pre_header: "r = r * 10 + V();\n",
        post_header: "r = r * 10 + V();\n",
        main: "int main() { int r = 0;\n#define V legacy::a\n#include \"twice.inc\"\n#undef V\n#define V legacy::b\n#include \"twice.inc\"\nreturn r; }\n",
        swap: &[
            ("acme::b\n", "acme::TMP\n"),
            ("V acme::a\n", "V acme::b\n"),
            ("acme::TMP\n", "acme::a\n"),
        ],
        pre: 34,
        post: 43,
        gcc: GccSupport::Both,
        expected_finding: ("changed", "main()"),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
    SameScopeShape {
        name: "body-second-becomes-first",
        pre_header: "r = r * 10 + V();\n",
        post_header: "r = r * 10 + V();\n",
        main: "int main() { int r = 0;\n#define V legacy::a\n#include \"twice.inc\"\n#undef V\n#define V legacy::b\n#include \"twice.inc\"\nreturn r; }\n",
        swap: &[("V acme::b\n", "V acme::a\n")],
        pre: 34,
        post: 33,
        gcc: GccSupport::Both,
        expected_finding: ("changed", "main()"),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
    SameScopeShape {
        name: "body-local-class",
        pre_header: "{ struct L : Base<Arg> {}; r = r * 10 + L::v; }\n",
        post_header: "{ struct L : acme::Base<Arg> {}; r = r * 10 + L::v; }\n",
        main: "LATERint main() { int r = 0; { using legacy::Base; using Arg = legacy::A;\n#include \"twice.inc\"\n} { using Arg = long;\n#include \"twice.inc\"\n} return r; }\n",
        swap: &[],
        pre: 34,
        post: 37,
        gcc: GccSupport::Both,
        expected_finding: ("changed", "main()"),
        engine_stop: "rejected",
        engine_publishes: false,
        ladders_stop: "base_verified",
        ladders_publishes: false,
    },
    SameScopeShape {
        name: "body-lambda",
        pre_header: "r = r * 10 + [](auto y) { return f(y); }(x);\n",
        post_header: "r = r * 10 + [](auto y) { return acme::f(y); }(x);\n",
        main: "LATERint main() { int r = 0; { legacy::A x;\n#include \"twice.inc\"\n} { long x = 0;\n#include \"twice.inc\"\n} return r; }\n",
        swap: &[],
        pre: 34,
        post: 37,
        gcc: GccSupport::Both,
        expected_finding: (
            "derived_changed",
            "main()::local(1)::operator()<long>(long) const::<definition>",
        ),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
    SameScopeShape {
        name: "overload-between-same-scope",
        pre_header: "inline int call(Arg x) { return f(x); }\n",
        post_header: "inline int call(Arg x) { return acme::f(x); }\n",
        main: "#define Arg legacy::A\n#include \"twice.inc\"\n#undef Arg\nLATER#define Arg long\n#include \"twice.inc\"\nint main() { return call(legacy::A{}) * 10 + call(0L); }\n",
        swap: &[],
        pre: 34,
        post: 37,
        gcc: GccSupport::Both,
        expected_finding: ("changed", "call(long)"),
        engine_stop: "rejected",
        engine_publishes: false,
        ladders_stop: "base_verified",
        ladders_publishes: false,
    },
    SameScopeShape {
        name: "default-argument",
        pre_header: "inline int NAME(int x = f(Arg{})) { return x; }\n",
        post_header: "inline int NAME(int x = acme::f(Arg{})) { return x; }\n",
        main: "#define Arg legacy::A\n#define NAME one\n#include \"twice.inc\"\n#undef Arg\n#undef NAME\nLATER#define Arg long\n#define NAME two\n#include \"twice.inc\"\nint main() { return one() * 10 + two(); }\n",
        swap: &[],
        pre: 34,
        post: 37,
        gcc: GccSupport::Both,
        expected_finding: ("changed", "two(int)"),
        engine_stop: "rejected",
        engine_publishes: false,
        ladders_stop: "base_verified",
        ladders_publishes: false,
    },
    SameScopeShape {
        name: "base-class-name",
        pre_header: "struct NAME : Base<Arg> {};\n",
        post_header: "struct NAME : acme::Base<Arg> {};\n",
        main: same_scope_two!(
            "using Arg = legacy::A;\n#define NAME One",
            "using Arg = long;\n#define NAME Two",
            "int main() { return u::One::v * 10 + w::Two::v; }\n"
        ),
        swap: &[],
        pre: 34,
        post: 37,
        gcc: GccSupport::Both,
        expected_finding: ("changed", "w::Two"),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
    SameScopeShape {
        name: "dependent-call-in-argument-list",
        pre_header: "template <class T> struct NAME { static constexpr int v = Hold<f(T{})>::v; };\n",
        post_header: "template <class T> struct NAME { static constexpr int v = Hold<acme::f(T{})>::v; };\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nLATER#define NAME Two\n#include \"twice.inc\"\nint main() { return One<legacy::A>::v * 10 + Two<long>::v; }\n",
        swap: &[],
        pre: 34,
        post: 37,
        gcc: GccSupport::RejectsPre,
        expected_finding: ("derived_changed", "Two<long>::v::<value>"),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
    SameScopeShape {
        name: "alias-template",
        pre_header: "template <class T> using NAME = Base<T>;\n",
        post_header: "template <class T> using NAME = acme::Base<T>;\n",
        main: same_scope_two!(
            "#define NAME One",
            "#define NAME Two",
            "int main() { return u::One<legacy::A>::v * 10 + w::Two<long>::v; }\n"
        ),
        swap: &[],
        pre: 34,
        post: 37,
        gcc: GccSupport::Both,
        expected_finding: ("derived_changed", "bindings in alias w::Two<long>"),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
    SameScopeShape {
        name: "using-declaration-one-scope",
        pre_header: "using NS::g;\n",
        post_header: "using NS::g;\n",
        main: "namespace legacy { inline int g(A) { return 3; } }\nnamespace other { inline int g(long) { return 4; } }\nnamespace trap { inline int g(long) { return 7; } }\nnamespace user {\n#define NS legacy\n#include \"twice.inc\"\n#undef NS\n#define NS other\n#include \"twice.inc\"\ninline int call() { return g(legacy::A{}) * 10 + g(0L); }\n}\nint main() { return user::call(); }\n",
        swap: &[("NS other\n", "NS trap\n")],
        pre: 34,
        post: 37,
        gcc: GccSupport::Both,
        expected_finding: ("added", "user::<using trap::g>"),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
    SameScopeShape {
        name: "using-directive-one-scope",
        pre_header: "using namespace NS;\n",
        post_header: "using namespace NS;\n",
        main: "namespace legacy { inline int g(A) { return 3; } }\nnamespace other { inline int g(long) { return 4; } }\nnamespace trap { inline int g(long) { return 7; } }\nnamespace user {\n#define NS legacy\n#include \"twice.inc\"\n#undef NS\n#define NS other\n#include \"twice.inc\"\ninline int call() { return g(legacy::A{}) * 10 + g(0L); }\n}\nint main() { return user::call(); }\n",
        swap: &[("NS other\n", "NS trap\n")],
        pre: 34,
        post: 37,
        gcc: GccSupport::Both,
        expected_finding: ("added", "user::<using_directive trap>"),
        engine_stop: "base_verified",
        engine_publishes: false,
        ladders_stop: "base_verified",
        ladders_publishes: false,
    },
    SameScopeShape {
        name: "unnamed-struct",
        pre_header: "struct { int v = V(); } NAME;\n",
        post_header: "struct { int v = V(); } NAME;\n",
        main: "#define NAME one\n#define V legacy::a\n#include \"twice.inc\"\n#undef NAME\n#undef V\n#define NAME two\n#define V legacy::b\n#include \"twice.inc\"\nint main() { return one.v * 10 + two.v; }\n",
        swap: &[("V acme::b\n", "V acme::c\n")],
        pre: 34,
        post: 37,
        gcc: GccSupport::Both,
        expected_finding: ("changed", "(anonymous struct for two)::v"),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
    SameScopeShape {
        name: "explicit-specialization",
        pre_header: "template <> struct S<Arg> { static constexpr int v = f(Arg{}); };\n",
        post_header: "template <> struct S<Arg> { static constexpr int v = acme::f(Arg{}); };\n",
        main: "template <class T> struct S;\n#define Arg legacy::A\n#include \"twice.inc\"\n#undef Arg\nLATER#define Arg long\n#include \"twice.inc\"\nint main() { return S<legacy::A>::v * 10 + S<long>::v; }\n",
        swap: &[],
        pre: 34,
        post: 37,
        gcc: GccSupport::Both,
        expected_finding: ("changed", "S<long>::v"),
        engine_stop: "rejected",
        engine_publishes: false,
        ladders_stop: "base_verified",
        ladders_publishes: false,
    },
    SameScopeShape {
        name: "namespace-scope-swap",
        pre_header: "inline int NAME() { return V(); }\n",
        post_header: "inline int NAME() { return V(); }\n",
        main: "#define NAME one\n#define V legacy::a\n#include \"twice.inc\"\n#undef NAME\n#undef V\n#define NAME two\n#define V legacy::b\n#include \"twice.inc\"\nint main() { return one() * 10 + two(); }\n",
        swap: &[
            ("V acme::b\n", "V acme::TMP\n"),
            ("V acme::a\n", "V acme::b\n"),
            ("V acme::TMP\n", "V acme::a\n"),
        ],
        pre: 34,
        post: 43,
        gcc: GccSupport::Both,
        expected_finding: ("changed", "two()"),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
    SameScopeShape {
        name: "anonymous-namespace-lambda-variable",
        pre_header: "namespace { auto NAME = [](auto y) { return f(y); }; }\n",
        post_header: "namespace { auto NAME = [](auto y) { return acme::f(y); }; }\n",
        main: "#define NAME one\n#include \"twice.inc\"\n#undef NAME\nLATER#define NAME two\n#include \"twice.inc\"\nint main() { return one(legacy::A{}) * 10 + two(0L); }\n",
        swap: &[],
        pre: 34,
        post: 37,
        gcc: GccSupport::Both,
        expected_finding: (
            "derived_changed",
            "(anonymous namespace)::two::local(0)::operator()<long>(long) const::<definition>",
        ),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
    SameScopeShape {
        name: "adjacent-nested-directives",
        pre_header: "using namespace legacy::NS;\n",
        post_header: "using namespace acme::NS;\n",
        main: "namespace legacy { namespace p { inline int g(A) { return 3; } } namespace q { inline int g(long) { return 4; } } namespace t { inline int g(long) { return 7; } } }\nnamespace user {\n#define NS p\n#include \"twice.inc\"\n#undef NS\n#define NS q\n#include \"twice.inc\"\ninline int call() { return g(legacy::A{}) * 10 + g(0L); }\n}\nint main() { return user::call(); }\n",
        swap: &[("NS q\n", "NS t\n")],
        pre: 34,
        post: 37,
        gcc: GccSupport::Both,
        expected_finding: ("added", "user::<using_directive acme::t>"),
        engine_stop: "pass_abandoned",
        engine_publishes: false,
        ladders_stop: "verify_rejected",
        ladders_publishes: false,
    },
    SameScopeShape {
        name: "adjacent-directives-second-hidden",
        pre_header: "using namespace NS;\n",
        post_header: "using namespace NS;\n",
        main: "namespace other { inline int k() { return 3; } }\nnamespace legacy { inline int g(long) { return 4; } }\nnamespace trap { inline int g(long) { return 7; } }\n#define NS other\n#include \"twice.inc\"\n#undef NS\n#define NS legacy\n#include \"twice.inc\"\nint main() { return k() * 10 + g(0L); }\n",
        swap: &[("NS acme\n", "NS trap\n")],
        pre: 34,
        post: 37,
        gcc: GccSupport::Both,
        expected_finding: ("added", "<using_directive trap>"),
        engine_stop: "base_verified",
        engine_publishes: false,
        ladders_stop: "base_verified",
        ladders_publishes: false,
    },
    SameScopeShape {
        name: "dep-member",
        pre_header: "template <class T> struct NAME { static constexpr int v = Hold<f(T{})>::v; };\n",
        post_header: "template <class T> struct NAME { static constexpr int v = Hold<f(T{})>::v; };\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\nnamespace other { constexpr int f(long) { return 4; } }\nnamespace trap { constexpr int f(long) { return 7; } }\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nusing other::f;\n#define NAME Two\n#include \"twice.inc\"\nint main() { return One<legacy::A>::v * 10 + Two<long>::v; }\n",
        swap: &[("using other::f;", "using trap::f;")],
        pre: 34,
        post: 37,
        gcc: GccSupport::RejectsBoth,
        expected_finding: ("derived_changed", "Two<long>::v::<value>"),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
    SameScopeShape {
        name: "dep-alias",
        pre_header: "template <class T> using NAME = Hold<f(T{})>;\n",
        post_header: "template <class T> using NAME = Hold<f(T{})>;\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\nnamespace other { constexpr int f(long) { return 4; } }\nnamespace trap { constexpr int f(long) { return 7; } }\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nusing other::f;\n#define NAME Two\n#include \"twice.inc\"\nint main() { return One<legacy::A>::v * 10 + Two<long>::v; }\n",
        swap: &[("using other::f;", "using trap::f;")],
        pre: 34,
        post: 37,
        gcc: GccSupport::RejectsBoth,
        expected_finding: ("derived_changed", "bindings in alias Two<long>"),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
    SameScopeShape {
        name: "dep-base",
        pre_header: "template <class T> struct NAME : Hold<f(T{})> {};\n",
        post_header: "template <class T> struct NAME : Hold<f(T{})> {};\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\nnamespace other { constexpr int f(long) { return 4; } }\nnamespace trap { constexpr int f(long) { return 7; } }\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nusing other::f;\n#define NAME Two\n#include \"twice.inc\"\nint main() { return One<legacy::A>::v * 10 + Two<long>::v; }\n",
        swap: &[("using other::f;", "using trap::f;")],
        pre: 34,
        post: 37,
        gcc: GccSupport::RejectsBoth,
        expected_finding: ("derived_changed", "bindings in the base-clause of Two<long>"),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
    SameScopeShape {
        name: "dep-return",
        pre_header: "template <class T> constexpr Hold<f(T{})> NAME(T) { return {}; }\n",
        post_header: "template <class T> constexpr Hold<f(T{})> NAME(T) { return {}; }\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\nnamespace other { constexpr int f(long) { return 4; } }\nnamespace trap { constexpr int f(long) { return 7; } }\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nusing other::f;\n#define NAME Two\n#include \"twice.inc\"\nint main() { return One(legacy::A{}).v * 10 + Two(0L).v; }\n",
        swap: &[("using other::f;", "using trap::f;")],
        pre: 34,
        post: 37,
        gcc: GccSupport::RejectsBoth,
        expected_finding: ("derived_changed", "Two<long>(long)::<definition>"),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
    SameScopeShape {
        name: "dep-variable",
        pre_header: "template <class T> constexpr int NAME = Hold<f(T{})>::v;\n",
        post_header: "template <class T> constexpr int NAME = Hold<f(T{})>::v;\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\nnamespace other { constexpr int f(long) { return 4; } }\nnamespace trap { constexpr int f(long) { return 7; } }\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nusing other::f;\n#define NAME Two\n#include \"twice.inc\"\nint main() { return One<legacy::A> * 10 + Two<long>; }\n",
        swap: &[("using other::f;", "using trap::f;")],
        pre: 34,
        post: 37,
        gcc: GccSupport::RejectsBoth,
        expected_finding: ("derived_changed", "Two<long>::<value>"),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
    SameScopeShape {
        name: "dep-default",
        pre_header: "template <class T, class U = Hold<f(T{})>> struct NAME { static constexpr int v = U::v; };\n",
        post_header: "template <class T, class U = Hold<f(T{})>> struct NAME { static constexpr int v = U::v; };\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\nnamespace other { constexpr int f(long) { return 4; } }\nnamespace trap { constexpr int f(long) { return 7; } }\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nusing other::f;\n#define NAME Two\n#include \"twice.inc\"\nint main() { return One<legacy::A>::v * 10 + Two<long>::v; }\n",
        swap: &[("using other::f;", "using trap::f;")],
        pre: 34,
        post: 37,
        gcc: GccSupport::RejectsBoth,
        expected_finding: ("derived_changed", "bindings in default argument 2 of Two for <long>"),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
    SameScopeShape {
        name: "dep-local",
        pre_header: "template <class T> int NAME(T) { Hold<f(T{})> h; return h.v; }\n",
        post_header: "template <class T> int NAME(T) { Hold<f(T{})> h; return h.v; }\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\nnamespace other { constexpr int f(long) { return 4; } }\nnamespace trap { constexpr int f(long) { return 7; } }\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nusing other::f;\n#define NAME Two\n#include \"twice.inc\"\nint main() { return One(legacy::A{}) * 10 + Two(0L); }\n",
        swap: &[("using other::f;", "using trap::f;")],
        pre: 34,
        post: 37,
        gcc: GccSupport::RejectsBoth,
        expected_finding: ("derived_changed", "Two<long>(long)::<definition>"),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
    SameScopeShape {
        name: "dep-direct",
        pre_header: "template <class T> int NAME(T t) { return f(t); }\n",
        post_header: "template <class T> int NAME(T t) { return f(t); }\n",
        main: "template <int N> struct Hold { static constexpr int v = N; };\nnamespace other { constexpr int f(long) { return 4; } }\nnamespace trap { constexpr int f(long) { return 7; } }\n#define NAME One\n#include \"twice.inc\"\n#undef NAME\nusing other::f;\n#define NAME Two\n#include \"twice.inc\"\nint main() { return One(legacy::A{}) * 10 + Two(0L); }\n",
        swap: &[("using other::f;", "using trap::f;")],
        pre: 34,
        post: 37,
        gcc: GccSupport::Both,
        expected_finding: ("derived_changed", "Two<long>(long)::<definition>"),
        engine_stop: "refusal_free",
        engine_publishes: true,
        ladders_stop: "refusal_free",
        ladders_publishes: true,
    },
];

/// Runs `slip migrate run` with `--judge-rounds 40` at `standard`, builds the
/// pre-image and (when published) post-image with Clang, and asserts both exit
/// with the same code.
fn migrate_at_forty(
    standard: &str,
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    options: &[&str],
) -> Run {
    migrate_within(JUDGE_ROUNDS, standard, tag, main, extra, options)
}

/// [`migrate_at_forty`] with another number of `--judge-rounds`.
fn migrate_within(
    judge_rounds: &str,
    standard: &str,
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    options: &[&str],
) -> Run {
    let root = test_root(tag);
    let declared = root.join("declared.decl");
    let opts: Vec<_> =
        options.iter().copied().chain(["--declared", declared.to_str().unwrap()]).collect();
    let flag = format!("-std={standard}");
    let summary = run_configured(&root, judge_rounds, main, "", extra, &opts, |db| {
        let raw = fs::read_to_string(db).unwrap();
        let with = format!("\"{flag}\"");
        fs::write(db, raw.replace("\"-std=c++20\"", &with)).unwrap();
    });
    let src = root.join("src");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let published = (!patch.is_empty()).then(|| root.join("vfs.json"));
    let build = |image: &str, vfs: Option<PathBuf>| -> i32 {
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
        proc::program(root.join("prog")).status().unwrap().code().unwrap()
    };
    let before = build("sources", None);
    let after = build("image", published);
    assert_eq!(before, after, "{tag}: value changed ({before} -> {after})\n{patch}");
    Run { root, summary, patch, code: before }
}

/// Checks that the front end records two distinct `#include` sites AT THE EXACT
/// BYTE OFFSET OF `name_at_issue` in `twice.inc`, and that the ordered lists of
/// `(row.entity, found_at_definition decls)` for the two inclusions differ.
///
/// Comparing the per-inclusion ordered entity lists (omitting `row.found`,
/// which holds a distinct `UsingShadow` per inclusion even when both inclusions
/// denote the same underlying entity, and comparing ordered lists rather than
/// any cross-inclusion pair of rows at a macro expansion) rejects textual copies
/// while accepting every program whose two inclusions truly denote different
/// entities at `name_at_issue`.
fn check_frontend_two_differing_readings_at_offset(
    tag: &str,
    standard: &str,
    header: &str,
    main: &str,
    name_at_issue: &str,
) -> Result<(), String> {
    let matches: Vec<usize> = header.match_indices(name_at_issue).map(|(i, _)| i).collect();
    if matches.len() != 1 {
        return Err(format!(
            "{tag} ({standard}): name_at_issue `{name_at_issue}` matched {} times in header `{header:?}`",
            matches.len()
        ));
    }
    let target_off = matches[0] as u32;
    let files = [("twice.inc", header), ("m.cpp", main)];
    let snippet = Snippet { files: &files, main: "m.cpp", include: &[""], std: standard };
    let extra = Extra { args: &[], target: None, ..Default::default() };
    let (result, errors) = parse_with_tables(&snippet, &extra, |p| {
        let mut by_inclusion: BTreeMap<u32, Vec<_>> = BTreeMap::new();
        let mut all_offsets: BTreeSet<u32> = BTreeSet::new();
        for (id, row) in p.ast.written_refs.iter() {
            let loc = p.sm.expansion_loc(row.range.lo);
            let Some((fid, off)) = p.sm.offset_of(loc) else { continue };
            let Some(path) = p.path(fid) else { continue };
            if !path.ends_with("twice.inc") {
                continue;
            }
            all_offsets.insert(off);
            if off != target_off {
                continue;
            }
            let inc = p.sm.include_loc(loc);
            let Some((_, inc_off)) = p.sm.offset_of(inc) else { continue };
            let defs = p
                .ast
                .written_refs
                .whole_definition_set(id)
                .map(|fs| fs.unwrap().decls.iter().map(|d| d.decl).collect::<Vec<_>>());
            by_inclusion.entry(inc_off).or_default().push((row.entity, defs));
        }
        let sides: Vec<_> = by_inclusion.into_values().collect();
        if sides.len() == 2 && sides[0] != sides[1] {
            return (Ok(()), p.errors);
        }
        let offsets: Vec<(u32, &str)> = all_offsets
            .into_iter()
            .map(|o| {
                let end = header.len().min(o as usize + 16);
                (o, &header[o as usize..end])
            })
            .collect();
        (
            Err(format!(
                "{tag} ({standard}): expected two differing per-inclusion entity lists at `{name_at_issue}` (offset {target_off}); saw {} inclusion(s) at {target_off}, all offsets in twice.inc: {offsets:?}",
                sides.len()
            )),
            p.errors,
        )
    })
    .expect("snippet parses");
    if errors != 0 {
        return Err(format!("{tag} ({standard}): {errors} parse errors"));
    }
    result
}

fn assert_frontend_has_two_differing_readings_at_one_offset(
    tag: &str,
    standard: &str,
    header: &str,
    main: &str,
    name_at_issue: &str,
) {
    if let Err(msg) =
        check_frontend_two_differing_readings_at_offset(tag, standard, header, main, name_at_issue)
    {
        panic!("{msg}");
    }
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
/// (`migrate_at_forty` already builds and runs the overlay with Clang).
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
    let mut plan_args = os(&["plan"]);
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

/// Control: when both inclusions name the SAME `legacy` entity at the name at
/// issue (whether directly, through a `using`-declaration shadow, or through
/// a multi-token macro expansion), the front-end proof must fail rather than
/// passing on unrelated local declarations or per-inclusion shadow decls.
#[test]
fn a_header_included_twice_proof_rejects_textual_copies() {
    let main = "\
template <int N> struct Hold { static constexpr int v = N; };
namespace legacy {
template <class T> struct Wrap { static constexpr int v = 3; };
inline int def_val() { return 3; }
constexpr int f(int) { return 3; }
}
using namespace legacy;
namespace ns1 {
#include \"twice.inc\"
}
namespace ns2 {
#include \"twice.inc\"
}
int main() {}
";
    for (name, header, name_at_issue) in [
        ("alias-template", "template <class T> using Pick = Wrap<T>;\n", "Wrap<T>"),
        ("default-argument", "inline int pick(int x = def_val()) { return x; }\n", "def_val()"),
        ("ordinary-vs-adl", "inline int call(int x) { return f(x); }\n", "f(x)"),
        (
            "base-class",
            "struct Derived : Wrap<int> { int get() const { return v; } };\ninline int use_derived() { return Derived{}.get(); }\n",
            "Wrap<int>",
        ),
        (
            "dependent-call",
            "template <class T> struct Box { static constexpr int val = Hold<f(T{})>::v; };\n",
            "f(T{})",
        ),
    ] {
        let res = check_frontend_two_differing_readings_at_offset(
            name,
            "c++17",
            header,
            main,
            name_at_issue,
        );
        assert!(
            res.is_err(),
            "{name}: front-end proof must reject textual copies resolving `{name_at_issue}` to the same entity"
        );
    }

    // Macro-spelled and using-declaration-shadowed copies built directly from
    // the table cases must also be rejected.
    let pub_case = |n: &str| PUBLISHED_CASES.iter().find(|c| c.name == n).unwrap();
    let twin_case = |n: &str| WRONG_TWIN_CASES.iter().find(|c| c.name == n).unwrap();

    let c_targ = pub_case("template-arg-list");
    let m_targ = c_targ.main.replace("legacy::W2", "legacy::W1");
    assert_ne!(m_targ, c_targ.main);

    let twin_targ = twin_case("template-arg-list");
    let twin_main = twin_targ.pre_main.replace(
        "template <class X> struct Wrap { static constexpr int v = 4; };",
        "using legacy::Wrap;",
    );
    assert_ne!(twin_main, twin_targ.pre_main);

    let c_using = pub_case("using-declaration");
    let m_using = c_using.main.replace("target = other", "target = legacy");
    assert_ne!(m_using, c_using.main);

    let c_base = pub_case("base-class");
    let m_base = c_base.main.replace("struct Base { int v = 4; };", "using legacy::Base;");
    assert_ne!(m_base, c_base.main);

    let c_alias = pub_case("alias-template");
    let m_alias = c_alias.main.replace(
        "template <class T> struct Wrap { static constexpr int v = 4; };",
        "using legacy::Wrap;",
    );
    assert_ne!(m_alias, c_alias.main);

    for (name, header, copy_main, at) in [
        ("copy-template-arg-list", c_targ.header, m_targ.as_str(), c_targ.name_at_issue),
        (
            "copy-twin-template-arg-list",
            twin_targ.pre_header,
            twin_main.as_str(),
            twin_targ.name_at_issue,
        ),
        ("copy-using-declaration", c_using.header, m_using.as_str(), c_using.name_at_issue),
        ("copy-base-class", c_base.header, m_base.as_str(), c_base.name_at_issue),
        ("copy-alias-template", c_alias.header, m_alias.as_str(), c_alias.name_at_issue),
    ] {
        let res =
            check_frontend_two_differing_readings_at_offset(name, "c++17", header, copy_main, at);
        assert!(
            res.is_err(),
            "{name}: front-end proof must reject macro-spelled or using-shadowed textual copy at `{at}`"
        );
    }
}

/// Right programs whose twice-included header is safely published by both the
/// judged engine (`--judge-rounds 40`) and site ladders across C++17 and C++23.
#[test]
fn a_header_included_twice_keeps_both_inclusions_distinct_when_published() {
    let _judge = by_digest();
    for case in PUBLISHED_CASES {
        for standard in STANDARDS {
            assert_frontend_has_two_differing_readings_at_one_offset(
                case.name,
                standard,
                case.header,
                case.main,
                case.name_at_issue,
            );
            for (mode_name, options) in [("engine", ENGINE), ("ladders", LADDERS_LIMITED)] {
                let tag = format!("twice-pub-{}-{mode_name}-{standard}", case.name);
                let run = migrate_at_forty(
                    standard,
                    &tag,
                    case.main,
                    &[("twice.inc", case.header)],
                    options,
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

/// Right programs that the judged engine (`--judge-rounds 40`) does not
/// publish (pinned with exact engine stop reason and refusal/unverified row
/// first, then site ladders).
#[test]
fn a_header_included_twice_right_program_not_published_by_engine() {
    let _back_out = back_out::back_out();
    for case in ENGINE_REFUSED_CASES {
        for standard in STANDARDS {
            assert_frontend_has_two_differing_readings_at_one_offset(
                case.name,
                standard,
                case.header,
                case.main,
                case.name_at_issue,
            );
            // Engine row first.
            let eng_tag = format!("twice-rnp-{}-engine-{standard}", case.name);
            let extra = [("twice.inc", case.header)];
            let mut eng = migrate_at_forty(standard, &eng_tag, case.main, &extra, ENGINE);
            let (mut stop, mut forward) = ("rejected", "nothing_to_propose");
            if engine_goes_on(&format!("rnp-{}", case.name), &eng).is_some() {
                // The first refusal is the answer with the budget of its search.
                let budget = first_search(&eng.summary).to_string();
                let tag = format!("{eng_tag}-first");
                eng = migrate_within(&budget, standard, &tag, case.main, &extra, ENGINE);
                (stop, forward) = ("budget_exhausted", "budget");
            }
            assert_eq!(eng.code, 7, "{eng_tag}");
            assert_gcc_exits(&format!("{eng_tag}-pre"), standard, &eng.root.join("src"), 7);
            assert_eq!((eng.stop(), &*eng.patch), (stop, ""), "{eng_tag}: {:?}", eng.summary);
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
            assert_eq!(get_str(jc, "stop"), Some(stop), "{eng_tag}: {jc:?}");
            assert_eq!(get_str(jc, "forward_stop"), Some(forward), "{eng_tag}: {jc:?}");
            let unverified = rows(jc, "unverified");
            assert_eq!(unverified.len(), 1, "{eng_tag}: {jc:?}");
            assert_eq!(
                get_str(&unverified[0], "reasons"),
                Some(case.engine_unverified_reason),
                "{eng_tag}: {jc:?}"
            );

            // Site ladders row second.
            let lad_tag = format!("twice-rnp-{}-ladders-{standard}", case.name);
            let lad = migrate_at_forty(
                standard,
                &lad_tag,
                case.main,
                &[("twice.inc", case.header)],
                LADDERS_LIMITED,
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

/// `twice.inc` is read below an alias of a namespace that moves and at file scope.
/// The alias is turned, so the first reading keeps its text and the second needs
/// `acme::v`. One text is written for both: the proposal compiles, and `other::g()`
/// gives 1, not 2. The judge refuses it; the site ladders go on to an image that
/// leaves the header alone.
#[test]
fn a_wrong_proposal_for_a_header_read_through_an_alias_and_without_it_is_refused() {
    let _back_out = back_out::back_out();
    let header = "inline int g() { return legacy::v; }\n";
    let main = "namespace legacy { inline int v = 1; namespace inner { inline int v = 2; } }
namespace other { namespace legacy = ::legacy::inner; }
namespace other {
#include \"twice.inc\"
}
#include \"twice.inc\"
int main() { return other::g() * 10 + g() - 14; }
";
    let proposed =
        main.replace("namespace legacy {", "namespace acme {").replace("::legacy", "::acme");
    assert!(proposed.contains("namespace legacy = ::acme::inner;"));
    for standard in ["c++17", "c++20", "c++23"] {
        for (options, stop) in [(ENGINE, "base_verified"), (LADDERS_LIMITED, "refusal_free")] {
            let tag = format!("twice-alias-{}-{standard}", options.concat());
            let run = migrate_at_forty(standard, &tag, main, &[("twice.inc", header)], options);
            assert_eq!((run.code, run.stop()), (7, stop), "{tag}: {:?}", run.summary);
            assert_eq!(run.patch.is_empty(), stop != "refusal_free", "{tag}: {}", run.patch);
            assert!(!run.patch.contains("+++ twice.inc"), "{tag}: {}", run.patch);
            assert_published_image_exits(&tag, standard, &run, 7);
        }
        let tag = format!("twice-alias-proposal-{standard}");
        let root = test_root(&tag);
        let [pre, post] = ["pre", "post"].map(|dir| root.join(dir));
        let header_after = header.replace("legacy", "acme");
        for (dir, main, header, value) in
            [(&pre, main, header, 7), (&post, &*proposed, &*header_after, 253)]
        {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("m.cpp"), main).unwrap();
            fs::write(dir.join("twice.inc"), header).unwrap();
            assert_compiled_exits(&tag, standard, dir, value);
        }
        let rule = Some("relocate legacy => :: acme\n");
        let (rc, out, err) = run_hand_verify(&root, standard, "m.cpp", &pre, &post, rule);
        assert_eq!(rc, 1, "{tag}: {out}\n{err}");
        let found = verify_finding_rows(&out);
        assert_eq!(found, [("changed".to_owned(), "other::g()".to_owned())], "{tag}: {out}");
    }
}

fn assert_directive_run(
    run: &Run,
    tag: &str,
    standard: &str,
    mode: &str,
    expected_code: i32,
    expect_loss: bool,
) {
    assert_eq!(run.code, expected_code, "{tag}");
    let [unit] = rows(&run.summary, "units") else {
        panic!("{tag}: {:?}", run.summary);
    };
    if expect_loss {
        assert!(run.patch.is_empty(), "{tag}: expected no image:\n{}", run.patch);
        let expected_stop = if mode == "engine" { "pass_abandoned" } else { "verify_rejected" };
        assert_eq!(run.stop(), expected_stop, "{tag}: {:?}", run.summary);
        let reasons: Vec<&str> = rows(unit, "refusal_reasons")
            .iter()
            .map(|v| match v {
                Value::Str(s) => s.as_str(),
                other => panic!("{tag}: unexpected refusal reason {other:?}"),
            })
            .collect();
        assert_eq!(reasons, ["map_failed"], "{tag}");
        let map_failure = rows(unit, "round_evidence")
            .iter()
            .find_map(|ev| get_str(ev, "map_failure"))
            .unwrap_or_default();
        assert!(
            map_failure.contains("requalify: a directive retarget at ")
                && map_failure.contains(" meets a claim of the plan (fail closed)"),
            "{tag}: unexpected map_failure `{map_failure}`"
        );
    } else {
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        assert!(!run.patch.is_empty(), "{tag}: control must publish");
        assert_published_image_exits(tag, standard, run, expected_code);
    }
}

/// KNOWN LOSS of `write_directive_edits`
/// (`crates/slip_refactor/src/relocate/requalify/claims.rs`), no owner until
/// seen on real code: a `using namespace` directive in a twice-included header
/// fails the unit's map (`requalify: a directive retarget at ... meets a claim
/// of the plan (fail closed)`) even when both inclusions read the same
/// namespace, because `write_directive_edits` keys its claims by `(file, lo, hi)`.
/// No wrong image is produced; controls with the directives written out publish
/// cleanly in both the judged engine and site ladders.
#[test]
fn a_header_included_twice_using_directive_known_loss_of_write_directive_edits() {
    let _back_out = back_out::back_out();
    // 1. Plain same-reading `using namespace legacy;` in `twice.inc`, compared
    //    with the control where the second directive is written out in `m.cpp`.
    let lib = "namespace legacy { inline int g() { return 3; } }\n";
    let inc = "#include \"twice.inc\"\n";
    let tail = "int main() { return ns1::h() + ns2::h(); }\n";
    let plain_header = "using namespace legacy;\n";
    for standard in STANDARDS {
        for (name, d2, expect_loss) in [("twice", inc, true), ("once", plain_header, false)] {
            let main = format!(
                "{lib}namespace ns1 {{\n{inc}inline int h() {{ return g(); }}\n}}\nnamespace ns2 {{\n{d2}inline int h() {{ return g(); }}\n}}\n{tail}"
            );
            for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS_LIMITED)] {
                let tag = format!("twice-dir-plain-{name}-{mode}-{standard}");
                let run = migrate_at_forty(
                    standard,
                    &tag,
                    &main,
                    &[("twice.inc", plain_header)],
                    options,
                );
                assert_directive_run(&run, &tag, standard, mode, 6, expect_loss);
            }
        }
    }

    // 2. Adjacent nested directives (`using namespace legacy::NS;` with NS=p
    //    then NS=q) vs written-out and macro-written-out controls.
    let adj_lib = "namespace legacy { struct A {}; namespace p { inline int g(A) { return 3; } } namespace q { inline int g(long) { return 4; } } }\nnamespace user {\n";
    let adj_tail = "inline int call() { return g(legacy::A{}) * 10 + g(0L); }\n}\nint main() { return user::call(); }\n";
    let adj_header = "using namespace legacy::NS;\n";
    for (name, body, expect_loss) in [
        ("written-out", "using namespace legacy::p;\nusing namespace legacy::q;\n".to_string(), false),
        (
            "macro-written-out",
            "#define NS p\nusing namespace legacy::NS;\n#undef NS\n#define NS q\nusing namespace legacy::NS;\n"
                .to_string(),
            false,
        ),
        ("adjacent", format!("#define NS p\n{inc}#undef NS\n#define NS q\n{inc}"), true),
        (
            "declaration-between",
            format!("#define NS p\n{inc}#undef NS\nint between;\n#define NS q\n{inc}"),
            true,
        ),
    ] {
        let used = body.contains("twice.inc");
        let main = format!("{adj_lib}{body}{}{adj_tail}", if used { "" } else { inc });
        let header = if used { adj_header } else { "int unused;\n" };
        if expect_loss {
            assert_frontend_has_two_differing_readings_at_one_offset(
                name,
                "c++17",
                header,
                &main,
                "NS;",
            );
        }
        for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS_LIMITED)] {
            let tag = format!("twice-dir-adj-{name}-{mode}");
            let run = migrate_at_forty("c++17", &tag, &main, &[("twice.inc", header)], options);
            assert_directive_run(&run, &tag, "c++17", mode, 34, expect_loss);
        }
    }
}

/// Every wrong twin returns 7 before and 50 after (first inclusion stays 3,
/// only the second inclusion flips 4 -> 47). Both the judged engine
/// (`--judge-rounds 40`) and site ladders end with their exact pinned status
/// (never publishing a wrong image), and `slip verify` rejects the hand image
/// with findings naming only the second inclusion's entity.
#[test]
fn a_header_included_twice_rejects_every_second_inclusion_wrong_twin() {
    let _back_out = back_out::back_out();
    for case in WRONG_TWIN_CASES {
        for standard in STANDARDS {
            assert_frontend_has_two_differing_readings_at_one_offset(
                case.name,
                standard,
                case.pre_header,
                case.pre_main,
                case.name_at_issue,
            );
            // 1. Pin exact engine and ladders outcomes on the pre-source; neither
            //    publishes a wrong image.
            for (mode_name, options, expected_stop, expected_publishes) in [
                ("engine", ENGINE, case.engine_stop, case.engine_publishes),
                ("ladders", LADDERS_LIMITED, case.ladders_stop, case.ladders_publishes),
            ] {
                let tag = format!("twice-wrong-{}-{mode_name}-{standard}", case.name);
                let run = migrate_at_forty(
                    standard,
                    &tag,
                    case.pre_main,
                    &[("twice.inc", case.pre_header)],
                    options,
                );
                assert_eq!(run.code, 7, "{tag}: pre-image exit");
                assert_eq!(run.stop(), expected_stop, "{tag}: {:?}", run.summary);
                if mode_name == "engine" {
                    assert_goes_on(&tag, &format!("wrong-{}", case.name), &run, expected_stop);
                }
                assert_eq!(
                    !run.patch.is_empty(),
                    expected_publishes,
                    "{tag}: published mismatch:\n{}",
                    run.patch
                );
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

/// Operand-only written-reference twins: every value, type, and exit code stays
/// identical (7 before and 7 after on Clang & GCC), and ONLY the second
/// inclusion's written name inside `decltype(...)` or `sizeof(...)` denotes
/// another function (`other::g` -> `trap::g`). `array-bound` is the
/// written-reference ledger's sole-witness program (the one shape accepted by
/// `slip verify` when the second inclusion's row is dropped or replaced by the
/// first's in `crates/slip_digest/src/operands/ledger.rs::build()`); `decltype`,
/// `alias-argument`, and `base-argument` are extra operand-only shapes that are
/// also witnessed by other digest rows.
#[test]
fn a_header_included_twice_rejects_operand_only_written_ref_twins() {
    let pre_main = "\
template <unsigned long N> struct Hold { static constexpr int v = N; };
namespace legacy { inline int g(int) { return 3; } }
namespace other { inline int g(int) { return 4; } }
namespace trap { inline int g(int) { return 47; } }
#define NS legacy
#define NAME one
#include \"twice.inc\"
#undef NS
#undef NAME
#define NS other
#define NAME two
#include \"twice.inc\"
int main() { return legacy::g(0) + other::g(0); }
";
    let right_main = pre_main.replace("legacy", "acme");
    let twin_main = right_main.replace("NS other", "NS trap");

    for (name, header, expected_finding) in [
        ("decltype", "inline decltype(NS::g(0)) NAME() { return 3; }\n", "two()::<operands>"),
        ("alias-argument", "using NAME = Hold<sizeof(NS::g(0))>;\n", "two::<operands>"),
        ("base-argument", "struct NAME : Hold<sizeof(NS::g(0))> {};\n", "two::<operands>"),
        ("array-bound", "extern char NAME[sizeof(NS::g(0))];\n", "two::<operands>"),
    ] {
        for standard in STANDARDS {
            assert_frontend_has_two_differing_readings_at_one_offset(
                name, standard, header, pre_main, "g(0)",
            );
            for (kind, post_main, expect_ok) in
                [("right", &right_main, true), ("twin", &twin_main, false)]
            {
                let tag = format!("twice-op-{name}-{kind}-{standard}");
                let root = test_root(&tag);
                let (pre, post) = (root.join("pre"), root.join("post"));
                for (dir, m) in [(&pre, pre_main), (&post, post_main.as_str())] {
                    fs::create_dir_all(dir).unwrap();
                    fs::write(dir.join("twice.inc"), header).unwrap();
                    fs::write(dir.join("m.cpp"), m).unwrap();
                }
                assert_compiled_exits(&format!("{tag}-pre"), standard, &pre, 7);
                assert_compiled_exits(&format!("{tag}-post"), standard, &post, 7);
                let (rc, out, err) = run_hand_verify(
                    &root,
                    standard,
                    "m.cpp",
                    &pre,
                    &post,
                    Some("relocate legacy => :: acme\n"),
                );
                if expect_ok {
                    assert_eq!(rc, 0, "{tag}: right image must verify:\n{out}\n{err}");
                    assert!(out.contains("observer verified 1"), "{tag}:\n{out}");
                } else {
                    assert_ne!(rc, 0, "{tag}: operand-only twin must not verify:\n{out}\n{err}");
                    assert!(
                        out.contains("outcome_verdict not_verified"),
                        "{tag}: expected not_verified:\n{out}"
                    );
                    let findings = verify_finding_rows(&out);
                    assert!(
                        findings
                            .iter()
                            .any(|(k, n)| k == "derived_changed" && n == expected_finding),
                        "{tag}: expected derived_changed `{expected_finding}` in {findings:?}\n{out}"
                    );
                    assert!(
                        findings.iter().all(|(_, n)| !n.starts_with("one")),
                        "{tag}: first inclusion must have no finding in {findings:?}\n{out}"
                    );
                }
            }
        }
    }
}

/// Compiles and runs `dir/m.cpp` with Clang (always required to succeed and
/// exit with `expected`) and GCC (`g++-13` or `g++`), where `gcc_rejects`
/// requires GCC to reject the program (due to GCC reporting `'f' was not
/// declared in this scope` for two equal `Hold<f(T{})>` template-id types even
/// without an included header) so a future GCC change is noticed.
fn assert_same_scope_exits(
    tag: &str,
    standard: &str,
    dir: &Path,
    expected: i32,
    gcc_rejects: bool,
) {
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
    if gcc_rejects {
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
            !out.status.success(),
            "{tag} ({standard}): expected g++ to reject this shape, but it compiled cleanly"
        );
    } else {
        assert_gcc_exits(tag, standard, dir, expected);
    }
}

/// Same-scope, single-entity, and dependent-expression shapes included twice:
/// every hand-made wrong twin changes exit code (`pre` -> `post`) on Clang (and
/// on GCC for every shape except the `Hold<f(T{})>` cases where GCC rejects two
/// equal `Hold<f(T{})>` types with `'f' was not declared in this scope`, which
/// is asserted explicitly), is rejected by `slip verify` with its pinned
/// finding row, and ends in the judged engine (`--judge-rounds 40`) and site
/// ladders with its pinned stop reason and publish state while preserving `pre`.
#[test]
fn a_header_included_twice_rejects_same_scope_and_dependent_twins() {
    let _back_out = back_out::back_out();
    for case in SAME_SCOPE_AND_DEP_SHAPES {
        for standard in STANDARDS {
            let main = format!("{SAME_SCOPE_LIB}{}", case.main.replace("LATER", SAME_SCOPE_LATER));
            let mut post_main = main.replace("legacy", "acme");
            for (from, to) in case.swap {
                assert!(post_main.contains(from), "{}: missing swap `{from}`", case.name);
                post_main = post_main.replacen(from, to, 1);
            }
            let tag = format!("twice-shape-{}-{standard}", case.name);
            let root = test_root(&tag);
            let (pre, post) = (root.join("pre"), root.join("post"));
            for (dir, h, m) in
                [(&pre, case.pre_header, &main), (&post, case.post_header, &post_main)]
            {
                fs::create_dir_all(dir).unwrap();
                fs::write(dir.join("twice.inc"), h).unwrap();
                fs::write(dir.join("m.cpp"), m).unwrap();
            }
            assert_same_scope_exits(
                &format!("{tag}-pre"),
                standard,
                &pre,
                case.pre,
                case.gcc.rejects_pre(),
            );
            assert_same_scope_exits(
                &format!("{tag}-post"),
                standard,
                &post,
                case.post,
                case.gcc.rejects_post(),
            );

            let (rc, out, err) = run_hand_verify(
                &root,
                standard,
                "m.cpp",
                &pre,
                &post,
                Some("relocate legacy => :: acme\n"),
            );
            assert_ne!(rc, 0, "{tag}: wrong twin must not verify:\n{out}\n{err}");
            assert!(
                out.contains("outcome_verdict not_verified"),
                "{tag}: expected not_verified:\n{out}"
            );
            let findings = verify_finding_rows(&out);
            let (want_kind, want_name) = case.expected_finding;
            assert!(
                findings.iter().any(|(k, n)| k == want_kind && n == want_name),
                "{tag}: expected finding ({want_kind:?}, {want_name:?}) in {findings:?}\n{out}"
            );

            for (mode, options, want_stop, want_pub) in [
                ("engine", ENGINE, case.engine_stop, case.engine_publishes),
                ("ladders", LADDERS_LIMITED, case.ladders_stop, case.ladders_publishes),
            ] {
                let mtag = format!("twice-shape-{}-{mode}-{standard}", case.name);
                let run = migrate_at_forty(
                    standard,
                    &mtag,
                    &main,
                    &[("twice.inc", case.pre_header)],
                    options,
                );
                assert_eq!(run.code, case.pre, "{mtag}");
                assert_eq!(run.stop(), want_stop, "{mtag}: {:?}", run.summary);
                if mode == "engine" {
                    assert_goes_on(&mtag, &format!("shape-{}", case.name), &run, want_stop);
                }
                assert_eq!(!run.patch.is_empty(), want_pub, "{mtag}: patch={}", run.patch);
                if !case.gcc.rejects_pre() {
                    assert_published_image_exits(&mtag, standard, &run, case.pre);
                }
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
                        symbols: None,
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

/// The twin of `macro-emitting-two-overloads` with the conjunct that fails in front. Kiln
/// WP-5745 gives a satisfaction no account if a conjunct stands behind an unsatisfied
/// one, so the second declaration's row is `derived_indeterminate`. It was
/// `derived_changed`. The image is refused before and after.
#[test]
fn wp802_a_conjunct_behind_an_unsatisfied_one_leaves_the_row_undecided() {
    let case = TWO_DECL_CASES.iter().find(|c| c.name == "macro-emitting-two-overloads").unwrap();
    let front = |body: &str| {
        let body = body.replace("sizeof(T) < 100 && T::w", "T::w && sizeof(T) < 100");
        body.replace("sizeof(T) < 100 && !T::w", "!T::w && sizeof(T) < 100")
    };
    for standard in CONCEPT_STANDARDS {
        let root = test_root(&format!("two-decl-front-{standard}"));
        let (pre, post) = (root.join("pre"), root.join("post"));
        for (dir, files) in [(&pre, case.files), (&post, case.post_files)] {
            fs::create_dir_all(dir).unwrap();
            for (rel, body) in files {
                let text = front(body);
                assert_ne!(&text, body, "{rel}");
                fs::write(dir.join(rel), text).unwrap();
            }
        }
        let (code, out, err) =
            run_hand_verify(&root.join("twin"), standard, case.main, &pre, &post, None);
        assert_ne!(code, 0, "{standard}: {out}\n{err}");
        let findings = verify_finding_rows(&out);
        let second: Vec<_> = findings
            .iter()
            .filter(|(_, name)| name.contains(case.second_finding_substr))
            .map(|(kind, _)| kind.as_str())
            .collect();
        assert!(
            second.contains(&"derived_indeterminate") && !second.contains(&"derived_changed"),
            "{standard}: {findings:?}"
        );
    }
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

            // Identity image verifies and twin fails with `derived_changed`
            // naming only the second declaration.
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
            assert_eq!(id_rc, 0, "{tag} identity: {id_out}\n{id_err}");
            assert!(id_out.contains("observer verified 1"), "{tag} identity: {id_out}");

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
