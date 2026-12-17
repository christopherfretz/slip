//! Review probes for the guarded/unguarded pair presence change. Each case
//! runs `migrate run` (the helper asserts the post image compiles under clang)
//! and, when an image is published, asserts strict `slip verify` passes.

use super::*;

const DEP: &str = "\
#pragma once
namespace legacy {
namespace detail {
struct Slow { int v; };
int hash_value(Slow x);
Slow floorDiv(Slow a, Slow b);
}
namespace sys {
int stays_sys();
int def_sys(int);
}
}
";

const OTHER_DETAIL_ONLY: &str = "\
namespace legacy {
namespace detail { int other_mover() { return 42; } }
}
";

const OTHER: &str = "\
namespace legacy {
namespace detail { int other_mover() { return 42; } }
namespace sys { int other_sys_mover() { return 43; } }
}
";

fn probe(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (String, Value) {
    let (patch, report, summary) = wp343_run_edited(tag, files, tus, false);
    eprintln!(
        "=== {tag}\n--- patch\n{patch}\n--- stop_reason {:?} plan_state {:?} pins_added {:?} overlay {:?}",
        get_str(&summary, "stop_reason"),
        get_str(&summary, "plan_state"),
        get_u64(&summary, "pins_added"),
        get_str(&summary, "overlay")
    );
    if !matches!(report, Value::Null) {
        wp343_verified(tag, &report, &patch);
    }
    (patch, summary)
}

/// Two nested guarded pairs in one TU (the session path handles exactly one):
/// out-of-line `detail::` and `sys::` declarators plus qualified calls.
#[test]
fn zz_two_guarded_pairs_with_declarators() {
    let m = "\
#include \"dep/slow.h\"
namespace legacy { int mover() { return 1; } }
using namespace legacy;
using namespace detail;
using namespace sys;
int detail::hash_value(Slow x) { return x.v; }
int sys::def_sys(int x) { return x + sys::stays_sys(); }
int use() { return mover() + detail::hash_value(Slow{1}) + sys::stays_sys(); }
";
    let (patch, _) = probe(
        "zz-two-guarded",
        &[("dep/slow.h", DEP), ("m.cpp", m), ("other.cpp", OTHER)],
        &["m.cpp", "other.cpp"],
    );
    assert!(patch.contains("m.cpp"), "m.cpp left unedited (fail closed): {patch}");
}

/// Unguarded Pair (movers in the same TU before the directive) with an
/// out-of-line `detail::` declarator of a stayer.
#[test]
fn zz_unguarded_pair_with_declarator() {
    let m = "\
#include \"dep/slow.h\"
namespace legacy {
int mover() { return 1; }
namespace detail { int moved_here() { return 2; } }
}
using namespace legacy;
using namespace detail;
int detail::hash_value(Slow x) { return x.v + moved_here(); }
int use() { return mover() + detail::hash_value(Slow{1}); }
";
    let (patch, _) = probe("zz-unguarded-decl", &[("dep/slow.h", DEP), ("m.cpp", m)], &["m.cpp"]);
    assert!(patch.contains("m.cpp"), "m.cpp left unedited (fail closed): {patch}");
}

/// A `detail::` qualifier inside namespace legacy (found by the enclosing
/// scope, not through the directive): not ambiguous after the pair.
#[test]
fn zz_qualifier_inside_root_namespace_body() {
    let m = "\
#include \"dep/slow.h\"
namespace legacy { int mover() { return 1; } }
using namespace legacy;
using namespace detail;
namespace legacy { int inner() { return detail::hash_value(detail::Slow{2}); } }
int use() { return mover() + detail::hash_value(Slow{1}) + inner(); }
";
    let (patch, _) = probe(
        "zz-inner-scope",
        &[("dep/slow.h", DEP), ("m.cpp", m), ("other.cpp", OTHER)],
        &["m.cpp", "other.cpp"],
    );
    assert!(patch.contains("m.cpp"), "m.cpp left unedited (fail closed): {patch}");
}

/// Owned header included after the paired directives in one TU and by a TU
/// without directives: its `detail::` qualifier is read in both contexts.
#[test]
fn zz_owned_header_after_directives() {
    let late = "\
#pragma once
inline int late_use() { return detail::hash_value(detail::Slow{3}); }
";
    let m = "\
#include \"dep/slow.h\"
namespace legacy { int mover() { return 1; } }
using namespace legacy;
using namespace detail;
#include \"late.h\"
int use() { return mover() + late_use(); }
";
    let n = "\
#include \"dep/slow.h\"
namespace legacy { namespace detail { int n_mover() { return 5; } } }
using namespace legacy;
#include \"late.h\"
int use_n() { return late_use(); }
";
    let (patch, _) = probe(
        "zz-late-header",
        &[("dep/slow.h", DEP), ("late.h", late), ("m.cpp", m), ("n.cpp", n), ("other.cpp", OTHER)],
        &["m.cpp", "n.cpp", "other.cpp"],
    );
    let _ = patch;
}

/// Qualifier in a function template body (non-dependent qualified call) and a
/// class member definition under the guarded pair.
#[test]
fn zz_template_and_member_bodies() {
    let m = "\
#include \"dep/slow.h\"
namespace legacy { int mover() { return 1; } }
using namespace legacy;
using namespace detail;
template <class T> int tpl(T t) { return detail::hash_value(Slow{int(t)}); }
struct User { int f(); };
int User::f() { return detail::hash_value(detail::Slow{4}) + tpl(1); }
int use() { return mover() + User{}.f(); }
";
    let (patch, _) = probe(
        "zz-template-member",
        &[("dep/slow.h", DEP), ("m.cpp", m), ("other.cpp", OTHER)],
        &["m.cpp", "other.cpp"],
    );
    assert!(patch.contains("m.cpp"), "m.cpp left unedited (fail closed): {patch}");
}

/// The macro-body case of the PR's own test, with its outcome pinned: which
/// outcome does the plan reach?
#[test]
fn zz_macro_body_outcome() {
    let dep = "#pragma once\nnamespace legacy {\nnamespace detail {\nint stays();\n}\n}\n";
    let m = "\
#include \"dep/macro.h\"
namespace legacy { int mover() { return 1; } }
using namespace legacy;
using namespace detail;
#define CALL_DETAIL() detail::stays()
int use_macro() { return CALL_DETAIL() + mover(); }
";
    let other = "namespace legacy { namespace detail { int other_mover() { return 2; } } }\n";
    let (patch, summary) = probe(
        "zz-macro-body",
        &[("dep/macro.h", dep), ("m.cpp", m), ("other.cpp", other)],
        &["m.cpp", "other.cpp"],
    );
    eprintln!("macro: m.cpp edited: {}", patch.contains("+++ b/m.cpp") || patch.contains("m.cpp"));
    let _ = summary;
}

/// Guarded pair whose nominee is written qualified from the root
/// (`using namespace legacy::detail;`) with an out-of-line declarator.
#[test]
fn zz_guarded_pair_qualified_nominee_declarator() {
    let m = "\
#include \"dep/slow.h\"
namespace legacy { int mover() { return 1; } }
using namespace legacy;
using namespace legacy::detail;
int detail::hash_value(Slow x) { return x.v; }
Slow detail::floorDiv(Slow a, Slow b) { return Slow{a.v / b.v}; }
int use() { return mover() + hash_value(floorDiv(Slow{4}, Slow{2})); }
";
    let (patch, _) = probe(
        "zz-qualified-nominee",
        &[("dep/slow.h", DEP), ("m.cpp", m), ("other.cpp", OTHER)],
        &["m.cpp", "other.cpp"],
    );
    assert!(patch.contains("m.cpp"), "m.cpp left unedited (fail closed): {patch}");
}

/// As `zz_guarded_pair_qualified_nominee_declarator`, with `sys` not moving.
#[test]
fn zz_guarded_pair_qualified_nominee_declarator_detail_only() {
    let m = "\
#include \"dep/slow.h\"
namespace legacy { int mover() { return 1; } }
using namespace legacy;
using namespace legacy::detail;
int detail::hash_value(Slow x) { return x.v; }
Slow detail::floorDiv(Slow a, Slow b) { return Slow{a.v / b.v}; }
int use() { return mover() + hash_value(floorDiv(Slow{4}, Slow{2})); }
";
    probe(
        "zz-qualified-nominee-d",
        &[("dep/slow.h", DEP), ("m.cpp", m), ("other.cpp", OTHER_DETAIL_ONLY)],
        &["m.cpp", "other.cpp"],
    );
}

/// The PR's `SlowDynamicAPInt` shape, but another sub-namespace (`sys`, not
/// nominated in m.cpp) also has movers elsewhere.
#[test]
fn zz_slow_apint_with_other_moving_subnamespace() {
    let m = "\
#include \"dep/slow.h\"
namespace legacy { int mover() { return 1; } }
using namespace legacy;
using namespace detail;
int detail::hash_value(Slow x) { return x.v; }
Slow detail::floorDiv(Slow a, Slow b) { return Slow{a.v / b.v}; }
int use() { return mover() + hash_value(floorDiv(Slow{4}, Slow{2})); }
";
    probe(
        "zz-slow-other-sub",
        &[("dep/slow.h", DEP), ("m.cpp", m), ("other.cpp", OTHER)],
        &["m.cpp", "other.cpp"],
    );
}

/// Same, with sys not moving (control).
#[test]
fn zz_slow_apint_detail_only_control() {
    let m = "\
#include \"dep/slow.h\"
namespace legacy { int mover() { return 1; } }
using namespace legacy;
using namespace detail;
int detail::hash_value(Slow x) { return x.v; }
Slow detail::floorDiv(Slow a, Slow b) { return Slow{a.v / b.v}; }
int use() { return mover() + hash_value(floorDiv(Slow{4}, Slow{2})); }
";
    probe(
        "zz-slow-control",
        &[("dep/slow.h", DEP), ("m.cpp", m), ("other.cpp", OTHER_DETAIL_ONLY)],
        &["m.cpp", "other.cpp"],
    );
}
