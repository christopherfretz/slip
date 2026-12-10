//! Review probes for WP-374 (Kiln fates for tier-1 sites).

use super::*;

/// Either the site is edited and the image keeps clang's verdict and exit, or
/// the round refuses and writes nothing. Never an accepted image that breaks.
fn zz_safe(tag: &str, done: &Done) -> bool {
    let e = engine(done);
    let img = t1_images(done);
    eprintln!(
        "{tag}: accepted={} edited={} clang_ok={} refusals={:?} subjects={:?}\n{img}",
        e.accepted, e.edited, e.clang_ok, e.refusals, e.refusal_subjects
    );
    if e.accepted && e.edited {
        assert!(e.clang_ok, "{tag}: accepted image fails clang\n{img}");
        let (pre, post) = case_exits(done, &["m.cpp"]);
        assert!(pre.is_some() && pre == post, "{tag}: exit pre={pre:?} post={post:?}\n{img}");
        true
    } else {
        for (rel, pre, _) in &done.fx.sources {
            assert_eq!(&engine_text(done, rel), pre, "{tag}: {rel} written by a refused round");
        }
        false
    }
}

/// Proof `a3` edge, the other side: the argument's FIRST token (the leader
/// `legacy`) is the `##` operand (`p##e`). The site must refuse `pasted`,
/// cause `paste_edge`, and write nothing (an edit makes `pacme::k`).
#[test]
fn zz_wp374_leader_paste_edge_refuses() {
    let src = "namespace legacy { inline int k = 1; }\nnamespace plegacy { inline int k = 2; }\n#define PL(e) ((e) + p##e)\nint main() { return PL(legacy::k) - 3; }\n";
    let done = converge("zz374_leader_edge", &[("m.cpp", src)], &one("m.cpp"), "");
    zz_safe("zz374_leader_edge", &done);
    assert_t1_refused("zz374_leader_edge", &done, "pasted");
    assert_eq!(t1_count(&done, "m4.rq.t1.paste_edge"), 1);
    assert_eq!(engine_text(&done, "m.cpp"), src);
}

/// The interior variant with the paste on BOTH sides of the argument
/// (`a##x##b`): `legacy::v` is interior, `x0` and `y0` are the edges.
#[test]
fn zz_wp374_interior_both_edges_pasted() {
    let src = "namespace legacy { inline int v = 1; }\nint kx0 = 5; int y0k = 7;\n#define BOTH(x) (k##x##k)\nint main() { return BOTH(x0 + legacy::v + y0) - 13; }\n";
    let done = converge("zz374_both_edges", &[("m.cpp", src)], &one("m.cpp"), "");
    assert!(zz_safe("zz374_both_edges", &done), "interior name should be edited");
    assert!(engine_text(&done, "m.cpp").contains("BOTH(x0 + acme::v + y0)"));
}

/// GNU `, ## __VA_ARGS__` (a common LLVM shape): with a non-empty variadic
/// argument nothing is joined. Edited or refused with pins, never broken.
#[test]
fn zz_wp374_gnu_comma_paste() {
    let src = "namespace legacy { inline int v = 1; }\ninline int f(int a, int b = 0) { return a + b; }\n#define CALLF(a, ...) f(a, ##__VA_ARGS__)\nint main() { return CALLF(0, legacy::v) - 1; }\n";
    let done = converge("zz374_gnu_comma", &[("m.cpp", src)], &one("m.cpp"), "");
    zz_safe("zz374_gnu_comma", &done);
}

/// A copy of an unqualified argument name read as a member (`s.x`): the
/// rung-3 edit of the other copy would write `s.::acme::v`.
#[test]
fn zz_wp374_member_copy() {
    let src = "#define MEM(x) (s.x + x)\nnamespace legacy { inline int v = 1; struct S { int v = 2; }; inline S s; inline int g() { return MEM(v); } }\nint main() { return legacy::g() - 3; }\n";
    let done = converge(
        "zz374_member",
        &[("m.cpp", src)],
        &one("m.cpp"),
        "stay legacy::g\nstay legacy::S\nstay legacy::s\n",
    );
    zz_safe("zz374_member", &done);
}

/// A copy used as a designator / label-like position the parser reads as no
/// reference: `.x = x` in a designated initializer.
#[test]
fn zz_wp374_designator_copy() {
    let src = "struct P { int v; };\n#define DES(x) (P{.x = x}.x)\nnamespace legacy { inline int v = 4; inline int g() { return DES(v); } }\nint main() { return legacy::g() - 4; }\n";
    let done = converge("zz374_designator", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::g\n");
    zz_safe("zz374_designator", &done);
}

/// Design macro-sites §6 A3 / WP-374 spec §3: a stringize-only run that an
/// invocation written inside the argument repeats (`ID_M(legacy::f)` inside
/// `STRX(..)`: the same bytes are a run of `STRX`'s argument and of `ID_M`'s)
/// is counted once.
#[test]
fn zz_wp374_stringize_only_nested_run_counted_once() {
    let src = "namespace legacy { inline int f() { return 1; } }\n#define STR(x) #x\n#define STRX(x) STR(x)\n#define ID_M(x) x\nint main() { return sizeof(STRX(ID_M(legacy::f))) == 10 ? 0 : 1; }\n";
    let done = converge("zz374_str_nested", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_eq!(t1_count(&done, "m4.rq.t1.stringize_only_runs"), 1);
}
