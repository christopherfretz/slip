//! Integration tests for paired/guarded directive presence in requalification:
//! a `Pair` or `PairGuarded` directive introduces (or requires) `<to>::<sub...>`
//! and every prefix under `--from` on `Side::M`, so unqualified qualifiers like
//! `detail::` under `using namespace legacy;` are recognized as ambiguous at
//! plan time rather than left unedited for the compiler to reject.

use super::*;

/// `SlowDynamicAPInt` shape: `using namespace legacy; using namespace detail;`
/// with out-of-line `detail::...` function and operator definitions whose
/// declarations stay while `legacy::detail` has movers only in another TU
/// (`PairGuarded`). Post-image compiles cleanly under `clang++` and passes
/// strict `slip verify` with zero pins.
#[test]
fn pair_presence_slow_dynamic_apint_declarators_compile_and_verify() {
    let dep = "\
#pragma once
namespace legacy {
namespace detail {
struct Slow { int v; };
int hash_value(Slow x);
Slow &operator+=(Slow &a, int b);
Slow floorDiv(Slow a, Slow b);
}
}
";
    let m_cpp = "\
#include \"dep/slow.h\"
namespace legacy {
struct Helper { int x; };
int helper_fn(Helper h) { return h.x; }
}
using namespace legacy;
using namespace detail;
int detail::hash_value(Slow x) { return x.v; }
Slow &detail::operator+=(Slow &a, int b) { a.v += b; return a; }
Slow detail::floorDiv(Slow a, Slow b) { return Slow{a.v / b.v}; }
int call_both() {
  Helper h{6};
  Slow a{helper_fn(h)};
  a += 2;
  return hash_value(floorDiv(a, Slow{2}));
}
";
    let other_cpp = "\
namespace legacy {
namespace detail {
int other_mover() { return 42; }
}
}
";
    let (patch, report, summary) = wp343_run_summary(
        "pair-presence-slow-apint",
        &[("dep/slow.h", dep), ("m.cpp", m_cpp), ("other.cpp", other_cpp)],
        &["m.cpp", "other.cpp"],
    );
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    assert!(patch.contains("using namespace legacy; using namespace ::acme;"), "{patch}");
    assert!(
        patch.contains("namespace acme { namespace detail { } } using namespace ::acme::detail;"),
        "{patch}"
    );
    assert!(patch.contains("int ::legacy::detail::hash_value(Slow x)"), "{patch}");
    assert!(patch.contains("Slow &::legacy::detail::operator+=(Slow &a, int b)"), "{patch}");
    assert!(
        patch.contains("Slow legacy::detail::floorDiv(Slow a, Slow b)")
            || patch.contains("Slow (::legacy::detail::floorDiv)(Slow a, Slow b)"),
        "{patch}"
    );
    wp343_verified("pair-presence-slow-apint", &report, &patch);
}

/// Non-declarator qualified call under a `PairGuarded` directive: keeps both
/// `using namespace legacy;` and `using namespace detail;` paired and
/// requalifies `detail::hash_value` to `::legacy::detail::hash_value`,
/// certified by Kiln.
#[test]
fn pair_presence_guarded_pair_requalifies_non_declarator_calls() {
    let dep = "\
#pragma once
namespace legacy {
namespace detail {
struct Slow { int v; };
int hash_value(Slow x);
}
}
";
    let m_cpp = "\
#include \"dep/slow.h\"
namespace legacy {
int mover() { return 1; }
}
using namespace legacy;
using namespace detail;
int use_qualified() {
  return mover() + detail::hash_value(Slow{3});
}
";
    let other_cpp = "\
namespace legacy {
namespace detail {
int other_mover() { return 2; }
}
}
";
    let (patch, report, summary) = wp343_run_summary(
        "pair-presence-non-declarator",
        &[("dep/slow.h", dep), ("m.cpp", m_cpp), ("other.cpp", other_cpp)],
        &["m.cpp", "other.cpp"],
    );
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    assert!(patch.contains("using namespace legacy; using namespace ::acme;"), "{patch}");
    assert!(
        patch.contains("namespace acme { namespace detail { } } using namespace ::acme::detail;"),
        "{patch}"
    );
    assert!(patch.contains("::legacy::detail::hash_value(Slow{3})"), "{patch}");
    wp343_verified("pair-presence-non-declarator", &report, &patch);
}

/// Nested `a::b::` under `PairGuarded`: synthesizing `acme::a::b` also makes
/// intermediate prefix `a::` ambiguous, so `a::in_a()`, `a::b::in_b()`,
/// `a::c::in_c()`, and `b::in_b()` (under `using namespace a;`) are all
/// disambiguated and certified.
#[test]
fn pair_presence_nested_prefixes_disambiguate_intermediate_and_leaf() {
    let dep = "\
#pragma once
namespace legacy {
namespace a {
int in_a();
namespace b { int in_b(); }
namespace c { int in_c(); }
}
}
";
    let m_cpp = "\
#include \"dep/nested.h\"
namespace legacy {
int mover_root() { return 1; }
}
using namespace legacy;
using namespace a;
using namespace a::b;
int use_nested() {
  return mover_root() + a::in_a() + a::b::in_b() + a::c::in_c() + b::in_b();
}
";
    let other_cpp = "\
namespace legacy {
namespace a {
int moved_in_a() { return 2; }
namespace b { int moved_in_b() { return 3; } }
}
}
";
    let (patch, report, summary) = wp343_run_summary(
        "pair-presence-nested",
        &[("dep/nested.h", dep), ("m.cpp", m_cpp), ("other.cpp", other_cpp)],
        &["m.cpp", "other.cpp"],
    );
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    assert!(
        patch.contains(
            "+  return mover_root() + ::legacy::a::in_a() + ::legacy::a::b::in_b() + ::legacy::a::c::in_c() + ::legacy::a::b::in_b();"
        ),
        "{patch}"
    );
    wp343_verified("pair-presence-nested", &report, &patch);
}

/// Inline namespaces below and above the paired nominee:
/// - Inline below nominee (`legacy::detail::inline v1`): written `detail::v1::stays()`
///   requalifies cleanly; omitted `detail::stays()` fails closed without a broken image.
/// - Inline above nominee (`legacy::inline v1::sub`): unguarded `Pair` requalifies
///   `v1::sub::stays()` cleanly.
#[test]
fn pair_presence_inline_namespaces_below_and_above_nominee() {
    // (1) Inline below nominee, written inline component: requalifies cleanly.
    let dep_below = "\
#pragma once
namespace legacy {
namespace detail {
inline namespace v1 {
int stays();
}
}
}
";
    let m_written = "\
#include \"dep/inline.h\"
namespace legacy { int mover() { return 1; } }
using namespace legacy;
using namespace detail;
int use_written() { return mover() + detail::v1::stays() + v1::stays(); }
";
    let other_below = "namespace legacy { namespace detail { int other_mover() { return 2; } } }\n";
    let (patch, report, summary) = wp343_run_summary(
        "pair-presence-inline-below-written",
        &[("dep/inline.h", dep_below), ("m.cpp", m_written), ("other.cpp", other_below)],
        &["m.cpp", "other.cpp"],
    );
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    assert!(patch.contains("::legacy::detail::v1::stays()"), "{patch}");
    wp343_verified("pair-presence-inline-below-written", &report, &patch);

    // (2) Inline below nominee, omitted inline component (`detail::stays()`):
    // fails closed cleanly: `m.cpp` freezes with `inline_view` (unedited) while
    // `other.cpp` still moves and strict verify passes on the partial plan.
    let m_omitted = "\
#include \"dep/inline.h\"
namespace legacy { int mover() { return 1; } }
using namespace legacy;
using namespace detail;
int use_omitted() { return mover() + detail::stays(); }
";
    let (patch, report, summary) = wp343_run_edited(
        "pair-presence-inline-below-omitted",
        &[("dep/inline.h", dep_below), ("m.cpp", m_omitted), ("other.cpp", other_below)],
        &["m.cpp", "other.cpp"],
        false,
    );
    assert_eq!(get_str(&summary, "plan_state"), Some("partial"), "{summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let m_unit = unit(&summary, "/m.cpp");
    assert_eq!(get_field(m_unit, "frozen"), Some(&Value::Bool(true)), "{m_unit:?}");
    assert_eq!(get_field(m_unit, "edited"), Some(&Value::Bool(false)), "{m_unit:?}");
    let other_unit = unit(&summary, "/other.cpp");
    assert_eq!(get_field(other_unit, "frozen"), Some(&Value::Bool(false)), "{other_unit:?}");
    assert_eq!(get_field(other_unit, "edited"), Some(&Value::Bool(true)), "{other_unit:?}");
    assert!(!patch.contains("m.cpp"), "frozen m.cpp must not be edited:\n{patch}");
    assert!(patch.contains("other.cpp"), "unrelated other.cpp should still move:\n{patch}");
    wp343_verified("pair-presence-inline-below-omitted", &report, &patch);

    // (3) Inline above nominee (`legacy::inline v1::sub`) with unguarded `Pair`.
    let dep_above = "\
#pragma once
namespace legacy {
inline namespace v1 {
namespace sub {
int stays();
}
}
}
";
    let m_above = "\
#include \"dep/inline_above.h\"
namespace legacy {
int mover() { return 1; }
inline namespace v1 {
namespace sub {
int moved_sub() { return 2; }
}
}
}
using namespace legacy;
using namespace v1::sub;
int use_above() { return mover() + moved_sub() + v1::sub::stays(); }
";
    let (patch, report, summary) = wp343_run_summary(
        "pair-presence-inline-above",
        &[("dep/inline_above.h", dep_above), ("m.cpp", m_above)],
        &["m.cpp"],
    );
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    assert!(patch.contains("::legacy::v1::sub::stays()"), "{patch}");
    wp343_verified("pair-presence-inline-above", &report, &patch);
}

/// Qualifier inside a macro body under `PairGuarded`: requalifies the macro
/// body to `::legacy::detail::stays()` and verifies cleanly.
#[test]
fn pair_presence_qualifier_inside_macro_body_is_safe() {
    let dep = "\
#pragma once
namespace legacy {
namespace detail {
int stays();
}
}
";
    let m_cpp = "\
#include \"dep/macro.h\"
namespace legacy { int mover() { return 1; } }
using namespace legacy;
using namespace detail;
#define CALL_DETAIL() detail::stays()
int use_macro() { return CALL_DETAIL() + mover(); }
";
    let other_cpp = "namespace legacy { namespace detail { int other_mover() { return 2; } } }\n";
    let (patch, report, summary) = wp343_run_summary(
        "pair-presence-macro-body",
        &[("dep/macro.h", dep), ("m.cpp", m_cpp), ("other.cpp", other_cpp)],
        &["m.cpp", "other.cpp"],
    );
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    assert!(patch.contains("#define CALL_DETAIL() ::legacy::detail::stays()"), "{patch}");
    wp343_verified("pair-presence-macro-body", &report, &patch);
}

/// Unguarded `Pair` (handled by AST namespace openings) and aliased
/// `PairGuarded` nominee (handled by `pair_paths`) both disambiguate `detail::`.
#[test]
fn pair_presence_unguarded_pair_and_aliased_nominee() {
    // (1) Unguarded `Pair` (mover precedes the directive; no empty stub emitted).
    let dep = "\
#pragma once
namespace legacy {
namespace detail {
int stays();
}
}
";
    let m_unguarded = "\
#include \"dep/unguarded.h\"
namespace legacy {
int mover() { return 1; }
namespace detail { int moved_here() { return 2; } }
}
using namespace legacy;
using namespace detail;
int use_unguarded() { return mover() + moved_here() + detail::stays(); }
";
    let (patch, report, summary) = wp343_run_summary(
        "pair-presence-unguarded",
        &[("dep/unguarded.h", dep), ("m.cpp", m_unguarded)],
        &["m.cpp"],
    );
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    assert!(
        patch.contains("using namespace ::legacy::detail; using namespace ::acme::detail;"),
        "{patch}"
    );
    assert!(!patch.contains("namespace acme { namespace detail"), "{patch}");
    assert!(patch.contains("::legacy::detail::stays()"), "{patch}");
    wp343_verified("pair-presence-unguarded", &report, &patch);

    // (2) Aliased `PairGuarded` nominee (`using namespace legacy::alias;`).
    let dep_alias = "\
#pragma once
namespace legacy {
namespace detail { int stays(); }
namespace alias = detail;
}
";
    let m_alias = "\
#include \"dep/alias.h\"
namespace legacy { int mover() { return 1; } }
using namespace legacy;
using namespace legacy::alias;
int use_aliased() { return mover() + detail::stays(); }
";
    let other_alias = "namespace legacy { namespace detail { int other_mover() { return 3; } } }\n";
    let (patch, report, summary) = wp343_run_summary(
        "pair-presence-aliased",
        &[("dep/alias.h", dep_alias), ("m.cpp", m_alias), ("other.cpp", other_alias)],
        &["m.cpp", "other.cpp"],
    );
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    assert!(
        patch.contains("namespace acme { namespace detail { } } using namespace ::acme::detail;"),
        "{patch}"
    );
    assert!(patch.contains("::legacy::detail::stays()"), "{patch}");
    wp343_verified("pair-presence-aliased", &report, &patch);
}
