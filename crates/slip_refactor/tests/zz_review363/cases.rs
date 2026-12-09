//! Review probes, round 1, for WP-363 (a function parameter pack brings the
//! `h_op` row when nothing else does). Each test states the behaviour the rule
//! should have; a failing one is a finding.

use super::{Done, converge, engine};

/// Whatever the engine planned, it must not be a wrong image: no `pin_none`, and an
/// edited image compiles and (on the verify target) verifies.
fn assert_sound(done: &Done) {
    let e = engine(done);
    assert_eq!(e.pin_none, 0, "pin_none\n{}", done.summary());
    if e.edited {
        assert!(e.clang_ok, "edited image does not compile\n{}", done.summary());
        assert_ne!(e.verified, Some(false), "verify rejects the edited image\n{}", done.summary());
    }
}

fn plan(tag: &str, src: &str, policy: &str) -> Done {
    let got = converge(tag, &[("t.cpp", src)], &[("t.cpp", &[])], policy);
    assert_sound(&got);
    got
}

/// Two packs with disjoint bringers. The first pack is not last, so it is
/// deduced from nothing and a call names it: `two<int>(b)` passes one `Box`
/// element and no `Wrap` one, `two<>(w)` one `Wrap` element and no `Box` one
/// (clang 19 accepts both). Each call finds `two` in `legacy::json` only through
/// the element it passes, so `two` must stay with `Box` (for the first call) and
/// with `Wrap` (for the second), or the plan must refuse. The intersection of the
/// two packs' sets is empty, so a rule that takes it makes no row and `two` moves
/// alone, which breaks both client calls.
#[test]
fn zz_r363_two_disjoint_packs_hold_or_refuse() {
    let src = "namespace legacy { namespace json {
template<class T> struct Box { T v; };
template<class T> struct Wrap { T v; };
template<class... Ts, class... Us> int two(const Box<Ts> &...bs, const Wrap<Us> &...ws) {
    return int(sizeof...(bs) + sizeof...(ws));
}
int unrelated() { return 42; }
} }
";
    let got = plan("zz_r363_two_disjoint_box", src, "stay legacy::json::Box");
    assert!(got.stays("legacy::json::two"), "{}", got.summary());
    let got = plan("zz_r363_two_disjoint_wrap", src, "stay legacy::json::Wrap");
    assert!(got.stays("legacy::json::two"), "{}", got.summary());
}

/// Two packs whose sets overlap in `Box`: every element of the second pack is a
/// `Wrap<Box<U>>`, which associates `Wrap` and `Box`. A call passing only `Box`
/// elements does not associate `Wrap`, so `Wrap` alone does not hold `two`; `Box`,
/// which every element of either pack brings, does. Kills a union of the packs'
/// sets in place of their intersection.
#[test]
fn zz_r363_two_overlapping_packs_take_the_intersection() {
    let src = "namespace legacy { namespace json {
template<class T> struct Box { T v; };
template<class T> struct Wrap { T v; };
template<class... Ts, class... Us> int two(const Box<Ts> &...bs, const Wrap<Box<Us>> &...ws) {
    return int(sizeof...(bs) + sizeof...(ws));
}
int unrelated() { return 42; }
} }
";
    let got = plan("zz_r363_two_overlap_box", src, "stay legacy::json::Box");
    assert!(got.stays("legacy::json::two"), "{}", got.summary());
    let got = plan("zz_r363_two_overlap_wrap", src, "stay legacy::json::Wrap");
    assert!(!got.stays("legacy::json::two"), "{}", got.summary());
}

/// A pack before a defaulted parameter. The pack is not last, so a call names it:
/// `pd<int>(b)` passes one `Box` element and omits `p` (clang 19 accepts it). That
/// call finds `pd` in `legacy::json` only through `Box`, so the first defaulted
/// parameter is not passed by every call that finds `pd` there, and `Path` alone
/// cannot be the row: with `Box` staying, `pd` must stay or the plan must refuse.
#[test]
fn zz_r363_pack_before_a_defaulted_parameter_holds_or_refuses() {
    let src = "namespace legacy { namespace json {
template<class T> struct Box { T v; };
struct Path { int p = 0; };
template<class... Ts> int pd(const Box<Ts> &...bs, Path p = Path{}) {
    return p.p + int(sizeof...(bs));
}
int unrelated() { return 42; }
} }
";
    let got = plan("zz_r363_pack_default_box", src, "stay legacy::json::Box");
    assert!(got.stays("legacy::json::pd"), "{}", got.summary());
}
