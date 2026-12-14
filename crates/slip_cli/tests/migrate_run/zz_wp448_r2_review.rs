//! Review probes, round 2, for WP-448 (Kiln pin through WP-5160). Not for landing as is.
use super::*;

/// YAMLParser's shape (round 1 F2): `using namespace legacy; using namespace detail;`
/// at file scope, only `legacy` has movers, `detail` holds only stayers, and the
/// unit defines `detail` stayers out of line (`T detail::f()`). Main pairs the
/// first directive and roots the follower; the image must verify.
#[test]
fn zz_wp448_r2_yaml_shape_follower_without_movers_verifies() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Tok { int v; };\nint stay_fn(int);\nbool dump(Tok);\n\
        struct Big { int v; Big operator+(long b) const; };\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n}\n";
    let (patch, report, summary) = wp343_run_summary(
        "zz-r2-yaml-shape",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n\
                 namespace legacy { int owned_fn() { return 1; } }\n\
                 int detail::stay_fn(int x) { return x + owned_fn(); }\n\
                 bool detail::dump(Tok t) { return t.v == stay_fn(0); }\n\
                 Big detail::Big::operator+(long b) const { return Big{v + int(b)}; }\n\
                 int user() { return owned_fn() + dep_anchor() + stay_fn(1) + (Big{1} + 2).v + dump(Tok{0}); }\n",
            ),
        ],
        &["a.cpp"],
    );
    eprintln!("PATCH\n{patch}\nSUMMARY {summary:?}\nREPORT {report:?}");
    assert!(patch.contains("+using namespace legacy; using namespace ::acme;"), "{patch}");
    assert!(patch.contains("+using namespace ::legacy::detail;"), "{patch}");
    wp343_verified("zz-r2-yaml-shape", &report, &patch);
}

/// As above, with an empty `detail` opening inside the unit's moved `legacy`
/// opening (the split then divides `detail`, and Kiln assumes the follower is
/// respelled). The image must verify.
#[test]
fn zz_wp448_r2_yaml_shape_with_an_empty_moved_detail_opening_verifies() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Tok { int v; };\nint stay_fn(int);\n\
        struct Big { int v; Big operator+(long b) const; };\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n}\n";
    let (patch, report, summary) = wp343_run_summary(
        "zz-r2-yaml-empty-opening",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\n\
                 namespace legacy { int owned_fn() { return 1; } namespace detail { } }\n\
                 using namespace legacy;\nusing namespace detail;\n\
                 int detail::stay_fn(int x) { return x + owned_fn(); }\n\
                 Big detail::Big::operator+(long b) const { return Big{v + int(b)}; }\n\
                 int user() { return owned_fn() + dep_anchor() + stay_fn(1) + (Big{1} + 2).v; }\n",
            ),
        ],
        &["a.cpp"],
    );
    eprintln!("PATCH\n{patch}\nSUMMARY {summary:?}\nREPORT {report:?}");
    wp343_verified("zz-r2-yaml-empty-opening", &report, &patch);
}

/// The follower's emptiness is per unit. `uses.h` holds both directives; `a.cpp`
/// has an empty moved `detail` opening (Empty in its TU) and defines the member
/// operator through the follower; `b.cpp` moves a `detail` member (not Empty in
/// its TU). Clang must accept both images (checked by the helper) and Verify must
/// not be fooled: a verified image here must also keep every binding.
#[test]
fn zz_wp448_r2_follower_emptiness_differs_between_includers() {
    let dep = "#pragma once\nnamespace legacy {\nint anchor();\nnamespace detail {\n\
        struct Big { int v; Big operator+(long b) const; };\n}\n}\n";
    let uses = "#pragma once\n#include \"dep/keep.h\"\nusing namespace legacy;\nusing namespace detail;\n";
    let a = "#include \"dep/keep.h\"\n\
        namespace legacy { int mover() { return 1; } namespace detail { } }\n\
        #include \"uses.h\"\n\
        Big detail::Big::operator+(long b) const { return Big{v + int(b)}; }\n\
        int affect() { return anchor() + mover() + (Big{1} + 2).v; }\n";
    let b = "#include \"dep/keep.h\"\n\
        namespace legacy { int mover2() { return 1; } namespace detail { int nested_mover() { return 2; } } }\n\
        #include \"uses.h\"\n\
        int second() { return anchor() + mover2() + nested_mover() + Big{3}.v; }\n";
    let (patch, report, summary) = wp343_run_edited(
        "zz-r2-split-emptiness",
        &[("dep/keep.h", dep), ("uses.h", uses), ("a.cpp", a), ("b.cpp", b)],
        &["a.cpp", "b.cpp"],
        false,
    );
    eprintln!("PATCH\n{patch}\nSUMMARY {summary:?}\nREPORT {report:?}");
    // Clang accepted both images (the helper asserts it); a verified report means
    // Verify proved every binding. Either outcome is fail-closed; record which.
    eprintln!("VERDICT {:?}", get_str(&report, "verdict"));
}
