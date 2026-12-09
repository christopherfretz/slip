//! Review probes, round 2, for WP-363 (one `h_op` row per pack or defaulted
//! parameter a call can pass alone). Each test states the behaviour the rule
//! should have; a failing one is a finding.

use super::{Done, converge, engine};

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

/// A pack after a defaulted parameter that brings the namespace: every call that
/// passes a `Box` element passes `p` first, so `Path` holds every call and `Box`
/// is not a row. With only `Box` staying, `tail` is free.
#[test]
fn zz_r363r2_pack_after_a_bringing_default_is_not_a_row() {
    let src = "namespace legacy { namespace json {
struct Path { int p = 0; };
template<class T> struct Box { T v; };
template<class... Ts> int tail(int n, Path p = Path{}, const Box<Ts> &...bs) {
    return n + p.p + int(sizeof...(bs));
}
int unrelated() { return 42; }
} }
";
    let got = plan("zz_r363r2_tail_box", src, "stay legacy::json::Box");
    assert!(!got.stays("legacy::json::tail"), "{}", got.summary());
    let got = plan("zz_r363r2_tail_path", src, "stay legacy::json::Path");
    assert!(got.stays("legacy::json::tail"), "{}", got.summary());
}

/// A pack before a non-bringing default, then a bringing default: `f<int>(b)`
/// passes only a `Box` element, `f<>(0, Path{})` only `Path` among the bringers.
/// Each is a row.
#[test]
fn zz_r363r2_pack_then_plain_default_then_bringing_default() {
    let src = "namespace legacy { namespace json {
struct Path { int p = 0; };
template<class T> struct Box { T v; };
template<class... Ts> int pdd(const Box<Ts> &...bs, int n = 0, Path p = Path{}) {
    return n + p.p + int(sizeof...(bs));
}
int unrelated() { return 42; }
} }
";
    let got = plan("zz_r363r2_pdd_box", src, "stay legacy::json::Box");
    assert!(got.stays("legacy::json::pdd"), "{}", got.summary());
    let got = plan("zz_r363r2_pdd_path", src, "stay legacy::json::Path");
    assert!(got.stays("legacy::json::pdd"), "{}", got.summary());
    let got = plan("zz_r363r2_pdd_neither", src, "stay legacy::json::unrelated");
    assert!(!got.stays("legacy::json::pdd"), "{}", got.summary());
}

/// A defaulted parameter whose bringers include every element's: `Wrap<Box<int>>`
/// brings `Wrap` and `Box`, so the `Box` row holds every call and `Wrap` alone
/// does not hold `pw`.
#[test]
fn zz_r363r2_default_row_implied_by_the_pack_row() {
    let src = "namespace legacy { namespace json {
template<class T> struct Box { T v; };
template<class T> struct Wrap { T v; };
template<class... Ts> int pw(const Box<Ts> &...bs, Wrap<Box<int>> w = {}) {
    return w.v.v + int(sizeof...(bs));
}
int unrelated() { return 42; }
} }
";
    let got = plan("zz_r363r2_pw_wrap", src, "stay legacy::json::Wrap");
    assert!(!got.stays("legacy::json::pw"), "{}", got.summary());
    let got = plan("zz_r363r2_pw_box", src, "stay legacy::json::Box");
    assert!(got.stays("legacy::json::pw"), "{}", got.summary());
}

/// Three packs, two disjoint and a third whose elements bring both: the third's
/// row is implied, the first two each hold.
#[test]
fn zz_r363r2_three_packs() {
    let src = "namespace legacy { namespace json {
template<class T> struct Box { T v; };
template<class T> struct Wrap { T v; };
template<class A, class B> struct Pair { A a; B b; };
template<class... Ts, class... Us, class... Vs>
int three(const Box<Ts> &...bs, const Wrap<Us> &...ws, const Pair<Box<Vs>, Wrap<Vs>> &...ps) {
    return int(sizeof...(bs) + sizeof...(ws) + sizeof...(ps));
}
int unrelated() { return 42; }
} }
";
    let got = plan("zz_r363r2_three_box", src, "stay legacy::json::Box");
    assert!(got.stays("legacy::json::three"), "{}", got.summary());
    let got = plan("zz_r363r2_three_wrap", src, "stay legacy::json::Wrap");
    assert!(got.stays("legacy::json::three"), "{}", got.summary());
    let got = plan("zz_r363r2_three_pair", src, "stay legacy::json::Pair");
    assert!(!got.stays("legacy::json::three"), "{}", got.summary());
}

/// Two disjoint packs where `Box` befriends `two`, so `two`'s first declaration is in
/// `Box`'s text and the `{Box}` row already holds. The `{Wrap}` row must still be
/// made: `two<>(w)` finds `two` only through `Wrap`.
#[test]
fn zz_r363r2_a_row_holding_already_keeps_the_next_row() {
    let src = "namespace legacy { namespace json {
template<class T> struct Wrap;
template<class T> struct Box {
    T v;
    template<class... Ts, class... Us> friend int two(const Box<Ts> &...bs, const Wrap<Us> &...ws);
};
template<class T> struct Wrap { T v; };
template<class... Ts, class... Us> int two(const Box<Ts> &...bs, const Wrap<Us> &...ws) {
    return int(sizeof...(bs) + sizeof...(ws));
}
int unrelated() { return 42; }
} }
";
    let got = plan("zz_r363r2_tied_box_wrap", src, "stay legacy::json::Wrap");
    assert!(got.stays("legacy::json::two"), "{}", got.summary());
}

/// The mirror: `Wrap` is defined first and befriends `two`.
#[test]
fn zz_r363r2_a_row_holding_already_keeps_the_next_row_mirror() {
    let src = "namespace legacy { namespace json {
template<class T> struct Box;
template<class T> struct Wrap {
    T v;
    template<class... Ts, class... Us> friend int two(const Box<Ts> &...bs, const Wrap<Us> &...ws);
};
template<class T> struct Box { T v; };
template<class... Ts, class... Us> int two(const Box<Ts> &...bs, const Wrap<Us> &...ws) {
    return int(sizeof...(bs) + sizeof...(ws));
}
int unrelated() { return 42; }
} }
";
    let got = plan("zz_r363r2_tied_wrap_box", src, "stay legacy::json::Box");
    assert!(got.stays("legacy::json::two"), "{}", got.summary());
}
