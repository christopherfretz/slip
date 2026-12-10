//! Review probes for the head-site package (WP-387). Each case states the
//! outcome a sound engine must give: never `pin_none`, and an accepted,
//! edited image only when clang accepts it, it exits as its pre image and
//! (in the verify target) `slip verify` accepts it.

use super::*;

/// The engine's outcome on `done`, printed, then held to the safety bar.
fn zz_safe(tag: &str, done: &Done, mains: &[&str]) {
    let e = engine(done);
    let heads: BTreeMap<&String, &u64> =
        e.counters.iter().filter(|(k, _)| k.contains(".head.") || k.contains("pin_none")).collect();
    eprintln!(
        "ZZ {tag}: accepted={} edited={} clang_ok={} verified={:?} pin_none={} refusals={:?} subjects={:?} counters={heads:?}\n{}\n{}",
        e.accepted,
        e.edited,
        e.clang_ok,
        e.verified,
        e.pin_none,
        e.refusals,
        e.refusal_subjects,
        t1_images(done),
        done.summary()
    );
    assert_eq!(e.pin_none, 0, "{tag}: pin_none");
    if e.accepted && e.edited {
        assert_t1_verified(tag, done, mains);
    }
}

/// One head's bytes `legacy` land twice: `Q(Foo)` (a head site, `Foo` moves)
/// and `Q(sub::Bar)` (no head site: its head `legacy::sub` is body and
/// argument, class X). `sub::Bar` stays. Writing `::acme` for `Foo` would
/// make `Q(sub::Bar)` read `::acme::sub::Bar`, which does not exist.
#[test]
fn zz_review_head_beside_mixed_head_landing() {
    let src = "namespace legacy { struct Foo { int v = 1; }; namespace sub { struct Bar { int v = 2; }; } }\n#define Q(x) legacy::x\nint main() { Q(Foo) f; Q(sub::Bar) b; return f.v + b.v - 3; }\n";
    let done = converge("zz_mixed", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::sub::Bar\n");
    zz_safe("zz_mixed", &done, &["m.cpp"]);
}

/// The same head's bytes land as a head site (`Q(get_B)`, moves) and with
/// an anchor written as file text after an empty argument (`Q() get_A`,
/// stays): `legacy::X86:: get_A()`.
#[test]
fn zz_review_head_beside_file_text_anchor() {
    let src = "namespace legacy { namespace X86 { inline int get_A() { return 1; } inline int get_B() { return 2; } } }\n#define Q(x) legacy::X86::x\nint main() { return Q(get_B)() + Q() get_A() - 3; }\n";
    let done =
        converge("zz_filetext", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::X86::get_A\n");
    zz_safe("zz_filetext", &done, &["m.cpp"]);
}

const ZZ_H: &str = "#pragma once\nnamespace legacy { namespace X86 { inline int get_A() { return 1; } inline int get_B() { return 2; } } }\n#define GET(N) legacy::X86::get_##N()\n";

/// p6a across two observers: `a.cpp` reads `GET(A)` (`get_A` stays),
/// `b.cpp` reads `GET(B)` (`get_B` moves). No one head serves both.
#[test]
fn zz_review_family_split_across_observers() {
    let a = "#include \"h.h\"\nint a() { return GET(A); }\n";
    let b = "#include \"h.h\"\nint a();\nint main() { return a() + GET(B) - 3; }\n";
    let done = converge(
        "zz_xobs",
        &[("h.h", ZZ_H), ("a.cpp", a), ("b.cpp", b)],
        &[("a.cpp", &[][..]), ("b.cpp", &[][..])],
        "stay legacy::X86::get_A\n",
    );
    zz_safe("zz_xobs", &done, &["a.cpp", "b.cpp"]);
}

/// A relative head expanded in two scopes whose `X86` are different
/// namespaces; both anchors stay (policy), `a::user` moves, `b::user` stays.
/// Rooted, the landings need `::legacy::a::X86` and `::legacy::b::X86`:
/// a split whose family has no mover. The cure is the moving holder.
#[test]
fn zz_review_family_split_without_a_moving_anchor() {
    let src = "namespace legacy {\nnamespace a { namespace X86 { inline int get_A() { return 1; } } }\nnamespace b { namespace X86 { inline int get_A() { return 2; } } }\n#define GET(N) X86::get_##N()\nnamespace a { inline int user() { return GET(A); } }\nnamespace b { inline int user() { return GET(A); } }\n}\nint main() { return legacy::a::user() + legacy::b::user() - 3; }\n";
    let policy = "stay legacy::a::X86::get_A\nstay legacy::b::X86::get_A\nstay legacy::b::user\n";
    let done = converge("zz_nomover", &[("m.cpp", src)], &one("m.cpp"), policy);
    zz_safe("zz_nomover", &done, &["m.cpp"]);
}

/// A stringized copy of a head-site expansion: `S(Q(Foo))` is
/// `"legacy::Foo"`; respelling the head changes the string (and the exit).
#[test]
fn zz_review_head_stringized_copy() {
    let src = "namespace legacy { struct Foo { int v = 1; }; }\n#define Q(x) legacy::x\n#define S2(x) #x\n#define S(x) S2(x)\nint main() { Q(Foo) f; const char *s = S(Q(Foo)); return f.v + (s[0] == 'l' ? 0 : 7) - 1; }\n";
    let done = converge("zz_str", &[("m.cpp", src)], &one("m.cpp"), "");
    zz_safe("zz_str", &done, &["m.cpp"]);
}

/// H5 with the `--to` name as a parameter: rooted, the head `::acme::X86`
/// would write `acme`, which `GET` substitutes. Must refuse `captured` or
/// keep the head as written.
#[test]
fn zz_review_h5_parameter_named_like_the_target() {
    let src = "namespace legacy { namespace X86 { inline int get_A() { return 1; } } }\n#define GET(acme, N) (legacy::X86::get_##N() + acme)\nint main() { return GET(0, A) - 1; }\n";
    let done = converge("zz_h5acme", &[("m.cpp", src)], &one("m.cpp"), "");
    zz_safe("zz_h5acme", &done, &["m.cpp"]);
    assert!(!engine_text(&done, "m.cpp").contains("::acme::X86::get_##N() + acme"));
}

/// The token-join check at a head site: `:` right before the head
/// (`?0:legacy::X86::...`). Rooted it would lex `:::`.
#[test]
fn zz_review_head_after_colon() {
    let src = "namespace legacy { namespace X86 { inline int get_A() { return 1; } } }\n#define GET(c, N) ((c)?0:legacy::X86::get_##N())\nint main() { return GET(false, A) - 1; }\n";
    let done = converge("zz_colon", &[("m.cpp", src)], &one("m.cpp"), "");
    zz_safe("zz_colon", &done, &["m.cpp"]);
}
