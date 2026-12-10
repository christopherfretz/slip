//! Review probes for WP-373, round 2: the lexer check on a written spelling
//! (`spell::spliced`, `Tokens::splice_keeps_tokens`). Each case states what
//! must hold: a spelling that would join its neighbour is refused, and one that
//! would not is still written (clang 19 accepts it, it exits as its pre image,
//! `slip verify` does not reject it).

use super::{Done, converge, engine, one, t1_images};

fn zz_sound(tag: &str, done: &Done) {
    let e = engine(done);
    let img = t1_images(done);
    assert_eq!(e.pin_none, 0, "{tag}: pin_none {:?}\n{img}", e.refusals);
    if e.accepted && e.edited {
        assert!(e.clang_ok, "{tag}: edited image does not compile {:?}\n{img}", e.counters);
        assert_ne!(e.verified, Some(false), "{tag}: verify rejects the edited image\n{img}");
    }
    eprintln!("{tag}: accepted={} edited={} refusals={:?}\n{img}", e.accepted, e.edited, e.refusals);
}

fn zz_refused(tag: &str, done: &Done, reason: &str) {
    zz_sound(tag, done);
    let e = engine(done);
    assert!(
        !e.accepted && e.refusals.iter().any(|r| r.split(' ').next() == Some(reason)),
        "{tag}: want `{reason}`, got {:?}\n{}",
        e.refusals,
        t1_images(done)
    );
}

fn zz_written(tag: &str, done: &Done, line: &str) {
    zz_sound(tag, done);
    let e = engine(done);
    assert!(e.accepted && e.edited && e.clang_ok, "{tag}: not written {:?}\n{}", e.refusals, t1_images(done));
    let text = super::engine_text(done, "m.cpp");
    assert!(text.contains(line), "{tag}: want `{line}`\n{}", t1_images(done));
}

/// Tier 0, `%` then a rooted name: `7%::acme::f()` lexes `%:` (the digraph
/// `#`) `:`. The lexer, not a `:` rule, must catch it: refused.
#[test]
fn zz_r2_t0_rooted_after_percent_digraph() {
    let src = "namespace legacy { inline int f() { return 1; } inline int k(int c) { return 7%f() - c; } }\nint main() { return legacy::k(0); }\n";
    let done = converge("zz_r2_pct", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::k\n");
    zz_refused("zz_r2_pct", &done, "spell_rejected");
}

/// Tier 0, a comment between the `:` and the name (`c?0:/**/f()`): the
/// comment separates the tokens, so the rooted spelling is written.
#[test]
fn zz_r2_t0_rooted_after_colon_and_comment_written() {
    let src = "namespace legacy { inline int f() { return 1; } inline int k(bool c) { return c?0:/**/f(); } }\nint main() { return legacy::k(false) - 1; }\n";
    let done = converge("zz_r2_cmt", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::k\n");
    zz_written(
        "zz_r2_cmt",
        &done,
        "return c?0:/**/::acme::f();",
    );
}

/// Tier 0, a line splice between the `:` and the name: the lexer sees `:::`.
#[test]
fn zz_r2_t0_rooted_after_colon_line_splice() {
    let src = "namespace legacy { inline int f() { return 1; } inline int k(bool c) { return c?0:\\\nf(); } }\nint main() { return legacy::k(false) - 1; }\n";
    let done = converge("zz_r2_spl", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::k\n");
    zz_refused("zz_r2_spl", &done, "spell_rejected");
}

/// Tier 0, a template argument right after `<` (`A<B>`): `<::acme` lexes `<`
/// `::` (the `<::` rule), so the rooted spelling is written, not refused.
#[test]
fn zz_r2_t0_rooted_after_less_written() {
    let src = "namespace legacy { template <class T> struct A { int v = 0; }; struct B {}; inline int k() { return A<B>{}.v; } }\nint main() { return legacy::k(); }\n";
    let done = converge("zz_r2_lt", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::k\n");
    zz_sound("zz_r2_lt", &done);
    let e = engine(&done);
    assert!(
        !e.refusals.iter().any(|r| r.starts_with("spell_rejected")),
        "zz_r2_lt: `<` refused {:?}\n{}",
        e.refusals,
        t1_images(&done)
    );
}

/// Tier 1, a macro argument written right after `:` (`ID(c?0:f())`).
#[test]
fn zz_r2_t1_rooted_after_colon_in_argument() {
    let src = "#define ID(x) x\nnamespace legacy { inline int f() { return 1; } inline int k(bool c) { return ID(c?0:f()); } }\nint main() { return legacy::k(false) - 1; }\n";
    let done = converge("zz_r2_arg", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::k\n");
    zz_refused("zz_r2_arg", &done, "spell_rejected");
}

/// Tier 2, a body name right after `<` (`static_cast<legacy::T>`): written
/// `static_cast<::acme::T>`, which clang accepts.
#[test]
fn zz_r2_t2_rooted_after_less_in_body_written() {
    let src = "namespace legacy { struct T { int v = 0; }; }\n#define MK(x) static_cast<legacy::T>(x)\nint main() { return MK(legacy::T{}).v; }\n";
    let done = converge("zz_r2_t2lt", &[("m.cpp", src)], &one("m.cpp"), "");
    zz_written("zz_r2_t2lt", &done, "#define MK(x) static_cast<::acme::T>(x)");
}

/// Tier 2, a body name after `%`: `%::acme` is `%:` `:`. Refused.
#[test]
fn zz_r2_t2_rooted_after_percent_in_body() {
    let src = "namespace legacy { inline int f() { return 1; } }\n#define MOD(c) ((c)%legacy::f())\nint main() { return MOD(7); }\n";
    let done = converge("zz_r2_t2pct", &[("m.cpp", src)], &one("m.cpp"), "");
    zz_refused("zz_r2_t2pct", &done, "spell_rejected");
}
