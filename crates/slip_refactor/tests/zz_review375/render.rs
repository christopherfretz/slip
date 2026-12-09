//! Review probes for WP-375 (tier-0/tier-1 readings of one site), rendered:
//! engine image, clang 19, exit status and, in `slip_cli`'s
//! `relocate_render_verify`, `slip verify`.

use super::*;

/// The engine's outcome of a case, printed for the review record.
fn zz_report(tag: &str, done: &Done, mains: &[&str], rels: &[&str]) -> (Option<i32>, Option<i32>) {
    let e = engine(done);
    let exits = if e.accepted && e.edited && e.clang_ok { case_exits(done, mains) } else { (None, None) };
    eprintln!(
        "{tag}: accepted={} edited={} clang_ok={} verified={:?} pin_none={} exits={exits:?} refusals={:?}",
        e.accepted, e.edited, e.clang_ok, e.verified, e.pin_none, e.refusals
    );
    for k in ["m4.rq.t0_clash", "m4.rq.t1.tier_unified", "m4.rq.t1.tier_clash", "m4.rq.t1.rung3"] {
        eprintln!("{tag}: {k}={}", t1_count(done, k));
    }
    for rel in rels {
        eprintln!("{tag}: --- {rel}\n{}", engine_text(done, rel));
    }
    exits
}

/// Never `wrong`: an accepted image clang accepts either exits as its pre image or
/// is rejected by verify (verify target).
fn zz_assert_not_wrong(tag: &str, done: &Done, exits: (Option<i32>, Option<i32>)) {
    let e = engine(done);
    assert_eq!(e.pin_none, 0, "{tag}: pin_none");
    if e.accepted && e.edited && e.clang_ok && exits.0 != exits.1 && verify_target() {
        assert_eq!(e.verified, Some(false), "{tag}: WRONG: exit changed {exits:?} and verify did not reject");
    }
}

/// Two-include `body.inc` (tier 0 twice), one reading moves (file scope,
/// `legacy::v`) and one stays (inside `other`, `legacy::inner::v` through the
/// alias, policy `stay legacy::inner::v`). Tier-0 "replace over keep" writes
/// `acme::v`, which the kept reading then binds to `::acme::v` (1, not 2).
const ZZ_T0_TWICE: &str = "namespace legacy { inline int v = 1; namespace inner { inline int v = 2; } }\nnamespace other { namespace legacy = ::legacy::inner; }\nnamespace other {\n#include \"body.inc\"\n}\n#include \"body.inc\"\nint main() { return other::g() * 10 + g() == 21 ? 0 : 1; }\n";

#[test]
fn zz_r375_t0_twice_replace_beside_keep_not_wrong() {
    let files = [("body.inc", "inline int g() { return legacy::v; }\n"), ("m.cpp", ZZ_T0_TWICE)];
    let done = converge("zz_r375_t0_keep", &files, &one("m.cpp"), "stay legacy::inner::v\n");
    let exits = zz_report("zz_r375_t0_keep", &done, &["m.cpp"], &["body.inc"]);
    zz_assert_not_wrong("zz_r375_t0_keep", &done, exits);
}

/// As above: the same rule as the tier-1 case (`rq_t1_tier0_replace_beside_tier1_keep_refuses`)
/// would refuse `uses_disagree` and leave `body.inc` unchanged. FAILS on the PR head
/// and on main alike (tier-0 "replace over keep", unchanged by WP-375): the image
/// writes `acme::v`; clang rejects it at link and verify rejects it (never wrong).
#[test]
fn zz_r375_t0_twice_replace_beside_keep_refuses() {
    let files = [("body.inc", "inline int g() { return legacy::v; }\n"), ("m.cpp", ZZ_T0_TWICE)];
    let done = converge("zz_r375_t0_keep_r", &files, &one("m.cpp"), "stay legacy::inner::v\n");
    zz_report("zz_r375_t0_keep_r", &done, &["m.cpp"], &["body.inc"]);
    assert_eq!(engine_text(&done, "body.inc"), "inline int g() { return legacy::v; }\n");
}

/// Three readings of one site: tier 1 at file scope (`legacy::v`), tier 0 at
/// file scope (`legacy::v`), tier 0 inside `other` (`legacy::inner::v` through
/// the alias). Two entities: refuse `uses_disagree`, `names.def` unchanged.
const ZZ_THREE: &str = "namespace legacy { inline int v = 1; namespace inner { inline int v = 2; } }\nnamespace other { namespace legacy = ::legacy::inner; }\n#define NAME(e) inline int f1() { return e; }\n#include \"names.def\"\n#undef NAME\ninline int NAME(int x) { return x; }\ninline int f2() { return 0 +\n#include \"names.def\"\n; }\nnamespace other {\ninline int f3() { return 0 +\n#include \"names.def\"\n; }\n}\nint main() { return f1() * 100 + f2() * 10 + other::f3() == 112 ? 0 : 1; }\n";

#[test]
fn zz_r375_three_readings_two_entities_refuse() {
    let files = [("names.def", "NAME(legacy::v)\n"), ("m.cpp", ZZ_THREE)];
    let done = converge("zz_r375_three", &files, &one("m.cpp"), "");
    let exits = zz_report("zz_r375_three", &done, &["m.cpp"], &["names.def"]);
    zz_assert_not_wrong("zz_r375_three", &done, exits);
    assert_eq!(engine_text(&done, "names.def"), "NAME(legacy::v)\n");
}

/// Three readings, one entity: all write `acme::v` (two at tier 0, one at tier
/// 1): one `replace`, verified, same exit.
const ZZ_THREE_SAME: &str = "namespace legacy { inline int v = 1; }\n#define NAME(e) inline int f1() { return e; }\n#include \"names.def\"\n#undef NAME\ninline int NAME(int x) { return x; }\ninline int f2() { return 0 +\n#include \"names.def\"\n; }\nnamespace other {\ninline int f3() { return 0 +\n#include \"names.def\"\n; }\n}\nint main() { return f1() * 100 + f2() * 10 + other::f3() == 111 ? 0 : 1; }\n";

#[test]
fn zz_r375_three_readings_one_entity_unify() {
    let files = [("names.def", "NAME(legacy::v)\n"), ("m.cpp", ZZ_THREE_SAME)];
    let done = converge("zz_r375_three_same", &files, &one("m.cpp"), "");
    let exits = zz_report("zz_r375_three_same", &done, &["m.cpp"], &["names.def"]);
    zz_assert_not_wrong("zz_r375_three_same", &done, exits);
    assert_t1_verified("zz_r375_three_same", &done, &["m.cpp"]);
    assert_eq!(engine_text(&done, "names.def"), "NAME(acme::v)\n");
}

/// Rule 3 across tiers, judged (the two-tier twin of
/// `rq_t1_arg_twice_unifies_at_rung_3`): `names.def`'s `NAME(legacy::x::f())` is
/// read at tier 1 inside `other` (through the alias `other::legacy = ::legacy`,
/// which stays with `legacy::k`) and at tier 0 at file scope. The readings differ
/// at their own rungs and agree rooted: one rung-3 `replace`
/// `NAME(::acme::x::f())` at tiers 0 and 1; clang accepts, same exit, and verify
/// reports only the alias (the known verdict of `assert_alias_target_changed`).
#[test]
fn zz_r375_rule3_across_tiers_judged() {
    let src = "namespace legacy { namespace x { inline int f() { return 1; } } inline int k() { return 0; } }\nnamespace other { namespace legacy = ::legacy; }\nnamespace other {\n#define NAME(e) inline int g2() { return e; }\n#include \"names.def\"\n#undef NAME\n}\ninline int NAME(int x) { return x; }\ninline int g1() { return 0 +\n#include \"names.def\"\n; }\nint main() { return g1() + other::g2() + legacy::k() - 2; }\n";
    let files = [("names.def", "NAME(legacy::x::f())\n"), ("m.cpp", src)];
    let done = converge("zz_r375_rule3", &files, &one("m.cpp"), "stay legacy::k\n");
    let exits = zz_report("zz_r375_rule3", &done, &["m.cpp"], &["names.def"]);
    zz_assert_not_wrong("zz_r375_rule3", &done, exits);
    assert_alias_target_changed("zz_r375_rule3", &done);
    assert_eq!(engine_text(&done, "names.def"), "NAME(::acme::x::f())\n");
    assert_eq!((t1_count(&done, "m4.rq.t1.rung3"), t1_count(&done, "m4.rq.t1.tier_unified")), (1, 1));
}

/// Settle's pins at a using-directive target: `h.inc`'s `using namespace legacy::x;`
/// included as code twice in one observer, inside `other` (the alias
/// `other::legacy = ::legacy::inner` makes it `legacy::inner::x`) and inside `third`
/// (`legacy::x`). Two entities: the readings need two texts. Wanted: a refusal
/// that pins something (never `pin_none`), never a map error, never wrong.
#[test]
fn zz_r375_t0_twice_directive_target() {
    let files = [
        ("h.inc", "using namespace legacy::x;\ninline int g() { return f(); }\n"),
        (
            "m.cpp",
            "namespace legacy { namespace x { inline int f() { return 1; } } namespace inner { namespace x { inline int f() { return 2; } } } }\nnamespace other { namespace legacy = ::legacy::inner; }\nnamespace other {\n#include \"h.inc\"\n}\nnamespace third {\n#include \"h.inc\"\n}\nint main() { return other::g() * 10 + third::g() == 21 ? 0 : 1; }\n",
        ),
    ];
    let done = converge("zz_r375_udir", &files, &one("m.cpp"), "");
    let exits = zz_report("zz_r375_udir", &done, &["m.cpp"], &["h.inc"]);
    zz_assert_not_wrong("zz_r375_udir", &done, exits);
}
