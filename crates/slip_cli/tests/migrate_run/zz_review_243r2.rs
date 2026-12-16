//! Round 2 review probes: the guarded pair session after the merge with
//! main's placement certification and directive retargets. Each case runs
//! `migrate run` (the helper asserts the post image compiles under clang) and,
//! when an image is published, asserts strict `slip verify` passes.

use super::*;

const DEP: &str = "\
#pragma once
namespace legacy {
namespace detail {
struct Slow { int v; };
int hash_value(Slow x);
Slow floorDiv(Slow a, Slow b);
}
}
";

const OTHER: &str = "\
namespace legacy {
namespace detail { int other_mover() { return 42; } }
}
";

fn probe(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (String, Value) {
    let (patch, report, summary) = wp343_run_edited(tag, files, tus, false);
    eprintln!(
        "=== {tag}\n--- patch\n{patch}\n--- stop_reason {:?} plan_state {:?} pins_added {:?}\n--- summary {summary:?}",
        get_str(&summary, "stop_reason"),
        get_str(&summary, "plan_state"),
        get_u64(&summary, "pins_added"),
    );
    if !matches!(report, Value::Null) {
        wp343_verified(tag, &report, &patch);
    }
    (patch, summary)
}

/// The `SlowDynamicAPInt` shape with the directives and declarators inside a
/// conditional arm the command observes (placement under observed arms).
#[test]
fn zz_r2_guarded_pair_in_conditional_arm() {
    let m = "\
#include \"dep/slow.h\"
namespace legacy { int mover() { return 1; } }
#ifndef NO_DETAIL
using namespace legacy;
using namespace detail;
int detail::hash_value(Slow x) { return x.v; }
Slow detail::floorDiv(Slow a, Slow b) { return Slow{a.v / b.v}; }
int use() { return mover() + hash_value(floorDiv(Slow{4}, Slow{2})); }
#endif
";
    let (patch, _) = probe(
        "zz-r2-arm",
        &[("dep/slow.h", DEP), ("m.cpp", m), ("other.cpp", OTHER)],
        &["m.cpp", "other.cpp"],
    );
    eprintln!("arm: m.cpp edited: {}", patch.contains("m.cpp"));
}

/// The `SlowDynamicAPInt` shape plus a second directive whose nominee moves
/// whole (`sys`, owned header, defined elsewhere): a retarget beside the
/// guarded pair.
#[test]
fn zz_r2_guarded_pair_beside_whole_moving_nominee() {
    let sys_h = "#pragma once\nnamespace legacy { namespace sys { int s(); } }\n";
    let m = "\
#include \"dep/slow.h\"
#include \"sys.h\"
namespace legacy { int mover() { return 1; } }
using namespace legacy;
using namespace detail;
using namespace sys;
int detail::hash_value(Slow x) { return x.v; }
int use() { return mover() + hash_value(Slow{4}) + s(); }
";
    let other = "\
#include \"sys.h\"
namespace legacy {
namespace detail { int other_mover() { return 42; } }
namespace sys { int s() { return 3; } }
}
";
    let (patch, _) = probe(
        "zz-r2-retarget",
        &[("dep/slow.h", DEP), ("sys.h", sys_h), ("m.cpp", m), ("other.cpp", other)],
        &["m.cpp", "other.cpp"],
    );
    eprintln!("retarget: m.cpp edited: {}", patch.contains("m.cpp"));
}
