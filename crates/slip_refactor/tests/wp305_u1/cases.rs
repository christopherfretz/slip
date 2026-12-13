//! WP-305 (U1): the fold-level `using namespace` decision (`keep`, `retarget`, `pair`)
//! and its fallbacks, end to end. Each case converges by the fold, is planned by the
//! engine (`engine_oracle`: the requalifier and the directive edits), is compiled with
//! clang 19 before and after, run, and (verify target) judged by `slip verify`.

use super::*;

const LIB: &str = "#pragma once\n\
     #include \"t.h\"\n\
     namespace legacy {\n\
     struct S { int v; };\n\
     int f();\n\
     namespace sub { inline int g() { return 2; } }\n\
     }\n";

/// `legacy::T` alone, so a policy stay of it keeps a whole file (no `Mixed` block).
const T_H: &str = "#pragma once\nnamespace legacy { struct T { int w; }; }\n";

/// The engine's image of `m.cpp`, after asserting the edit set was accepted and the
/// image exits as the pre image does (0).
fn accepted_m(tag: &str, done: &Done) -> String {
    let e = engine(done);
    assert!(e.accepted, "{tag}: {:?}\n{}", e.refusals, done.summary());
    assert_eq!(rq_same_exit(tag, done, &["m.cpp"]), Some(0));
    engine_text(done, "m.cpp")
}

/// `retarget`: every unit reached through `using namespace legacy;` moves, so the
/// directive is rewritten `using namespace acme;` and no name it reaches is respelled
/// (`sub::g` included: `sub` is found through it).
#[test]
fn u1_retarget_every_reached_unit_moves() {
    let files = [
        ("lib.h", LIB),
        ("t.h", T_H),
        (
            "m.cpp",
            "#include \"lib.h\"\nusing namespace legacy;\n\
             int legacy::f() { return 3; }\n\
             int main() { S s{4}; T t{0}; return f() + s.v + t.w + sub::g() - 9; }\n",
        ),
    ];
    let done = rq_case("u1_retarget", &files, &["m.cpp"]);
    let m = accepted_m("u1_retarget", &done);
    assert!(m.contains("using namespace acme;"), "{m}");
    assert!(m.contains("S s{4}; T t{0}; return f() + s.v + t.w + sub::g() - 9;"), "{m}");
}

/// `pair`: `T` stays (policy), `S` and the rest move; both are reached through the
/// directive, so it is kept and `using namespace ::acme;` is written after it. Neither
/// `S` nor `T` is respelled: each is found through one of the two.
#[test]
fn u1_pair_reached_units_on_both_sides() {
    let files = [
        ("lib.h", LIB),
        ("t.h", T_H),
        (
            "m.cpp",
            "#include \"lib.h\"\nusing namespace legacy;\n\
             int legacy::f() { return 3; }\n\
             int main() { S s{4}; T t{0}; return f() + s.v + t.w - 7; }\n",
        ),
    ];
    let done = converge("u1_pair", &files, &one("m.cpp"), "stay legacy::T\n");
    assert!(done.stays("legacy::T") && !done.stays("legacy::S"), "{}", done.summary());
    let m = accepted_m("u1_pair", &done);
    assert!(m.contains("using namespace legacy; using namespace ::acme;\n"), "{m}");
    assert!(m.contains("S s{4}; T t{0}; return f() + s.v + t.w - 7;"), "{m}");
}

/// `pair` with a nested namespace on both sides: `sub` keeps `stay legacy::sub::h` and
/// moves `g`, so `sub` is declared under both roots and `sub::g` is ambiguous through
/// the pair: it alone is respelled (to `acme::sub::g`).
#[test]
fn u1_pair_nested_namespace_on_both_sides_is_spelled() {
    let lib = "#pragma once\n\
         #include \"t.h\"\n#include \"h.h\"\n\
         namespace legacy {\n\
         struct S { int v; };\n\
         namespace sub { inline int g() { return 2; } }\n\
         }\n";
    let files = [
        ("lib.h", lib),
        ("t.h", T_H),
        (
            "h.h",
            "#pragma once\nnamespace legacy { namespace sub { inline int h() { return 1; } } }\n",
        ),
        (
            "m.cpp",
            "#include \"lib.h\"\nusing namespace legacy;\n\
             int main() { S s{4}; T t{0}; return s.v + t.w + sub::g() - 6; }\n",
        ),
    ];
    let done =
        converge("u1_pair_ns", &files, &one("m.cpp"), "stay legacy::T\nstay legacy::sub::h\n");
    let m = accepted_m("u1_pair_ns", &done);
    assert!(m.contains("using namespace legacy; using namespace ::acme;\n"), "{m}");
    assert!(m.contains("S s{4}; T t{0};"), "{m}");
    assert!(m.contains("acme::sub::g()"), "{m}");
}

/// `pair` (WP-343, `spec/landed/migrate/WP-343.md`): the only unit reached through
/// the directive (`T`) stays, but `legacy::f` moves, so the nominee keeps a part on
/// each side and both nominations are written; nothing reached is respelled.
#[test]
fn u1_pair_when_every_reached_unit_stays() {
    let files = [
        ("lib.h", LIB),
        ("t.h", T_H),
        (
            "m.cpp",
            "#include \"lib.h\"\nusing namespace legacy;\n\
             int legacy::f() { return 3; }\n\
             int main() { T t{0}; return t.w + legacy::f() - 3; }\n",
        ),
    ];
    let done = converge("u1_keep", &files, &one("m.cpp"), "stay legacy::T\n");
    let m = accepted_m("u1_keep", &done);
    assert!(m.contains("using namespace legacy; using namespace ::acme;\n"), "{m}");
    assert!(!m.contains("namespace acme { }"), "{m}");
    assert!(m.contains("T t{0}; return t.w + acme::f() - 3;"), "{m}");
}

/// Fallback (Scope 5): a directive written by a macro is kept; the names it reaches
/// are respelled one by one, as before U1.
#[test]
fn u1_macro_body_directive_falls_back_per_use() {
    let files = [
        ("lib.h", LIB),
        ("t.h", T_H),
        (
            "m.cpp",
            "#include \"lib.h\"\n#define USE_LEGACY using namespace legacy;\nUSE_LEGACY\n\
             int legacy::f() { return 3; }\n\
             int main() { S s{4}; return f() + s.v - 7; }\n",
        ),
    ];
    let done = converge("u1_macro", &files, &one("m.cpp"), "stay legacy::T\n");
    let m = accepted_m("u1_macro", &done);
    assert!(m.contains("USE_LEGACY\n"), "{m}");
    assert!(!m.contains("using namespace ::acme;"), "{m}");
    assert!(m.contains("::acme::S s{4}; return ::acme::f() + s.v - 7;"), "{m}");
}

/// Fallback (Scope 5): a directive in a read-only file is kept; the owned names it
/// reaches are respelled one by one.
#[test]
fn u1_readonly_directive_falls_back_per_use() {
    let files = [
        ("lib.h", LIB),
        ("t.h", T_H),
        (
            "dep/d.h",
            "#pragma once\nnamespace legacy { inline int d() { return 1; } }\nusing namespace legacy;\n",
        ),
        (
            "m.cpp",
            "#include \"lib.h\"\n#include \"dep/d.h\"\n\
             int legacy::f() { return 3; }\n\
             int main() { S s{4}; return f() + s.v + d() - 8; }\n",
        ),
    ];
    let done = rq_case("u1_readonly", &files, &["m.cpp"]);
    let m = accepted_m("u1_readonly", &done);
    assert!(m.contains("::acme::S s{4}; return ::acme::f() + s.v + d() - 8;"), "{m}");
}

/// The null-move invariant (WP-305, design `conv-plan-2.md` F2): a name whose found
/// declarations and holder all stay, reached only through directives that are `keep`,
/// gets no claim. F2's shapes: a static data member of a staying class defined at file
/// scope whose initialiser names a nested namespace's enumerators from a macro
/// (`ARMAttributeParser.cpp`), and member functions of a staying class template
/// defined at file scope by a macro through a second directive (`CommandLine.cpp`).
/// Everything stays: the edit set is empty.
#[test]
fn u1_null_move_invariant_f2_shapes() {
    let lib = "#pragma once\n\
         namespace legacy {\n\
         namespace Attrs { enum Attr { A = 1, B = 2 }; }\n\
         struct Parser { using H = int (Parser::*)(); struct D { int a; H h; }; \
         int A(); int B(); static const D table[]; };\n\
         namespace cl { template <class T> struct parser; \
         template <> struct parser<int> { int diff(int v) const; }; \
         template <> struct parser<long> { int diff(long v) const; }; \
         inline int name() { return 1; } }\n\
         }\n";
    let files = [
        ("lib.h", lib),
        (
            "m.cpp",
            "#include \"lib.h\"\nusing namespace legacy;\nusing namespace cl;\n\
             #define HANDLER(x) { Attrs::x, &Parser::x }\n\
             const Parser::D Parser::table[] = { HANDLER(A), HANDLER(B) };\n\
             int Parser::A() { return 1; }\nint Parser::B() { return 2; }\n\
             #define DIFF(T) int parser<T>::diff(T v) const { return name() + int(v); }\n\
             DIFF(int)\nDIFF(long)\n\
             int main() { return Parser::table[1].a + parser<int>{}.diff(0) - 3; }\n",
        ),
    ];
    let done = converge("u1_null_move", &files, &one("m.cpp"), "stay legacy::*\n");
    // The edit set is empty: the engine refuses it as `no_edit` and claims nothing.
    let e = engine(&done);
    assert_eq!(e.refusals, ["no_edit +0..0"], "{}", done.summary());
    assert!(!e.edited);
}

/// F2's shapes when everything moves: the directives are retargeted (the second one,
/// `using namespace cl;`, follows the first), and no name in either macro body needs
/// an edit: neither is refused `macro_body`.
#[test]
fn u1_f2_shapes_all_move_no_macro_body() {
    let lib = "#pragma once\n\
         namespace legacy {\n\
         namespace Attrs { enum Attr { A = 1, B = 2 }; }\n\
         struct Parser { using H = int (Parser::*)(); struct D { int a; H h; }; \
         int A(); int B(); static const D table[]; };\n\
         namespace cl { template <class T> struct parser; \
         template <> struct parser<int> { int diff(int v) const; }; \
         template <> struct parser<long> { int diff(long v) const; }; \
         inline int name() { return 1; } }\n\
         }\n";
    let files = [
        ("lib.h", lib),
        (
            "m.cpp",
            "#include \"lib.h\"\nusing namespace legacy;\nusing namespace cl;\n\
             #define HANDLER(x) { Attrs::x, &Parser::x }\n\
             const Parser::D Parser::table[] = { HANDLER(A), HANDLER(B) };\n\
             int Parser::A() { return 1; }\nint Parser::B() { return 2; }\n\
             #define DIFF(T) int parser<T>::diff(T v) const { return name() + int(v); }\n\
             DIFF(int)\nDIFF(long)\n\
             int main() { return Parser::table[1].a + parser<int>{}.diff(0) - 3; }\n",
        ),
    ];
    let done = rq_case("u1_f2_move", &files, &["m.cpp"]);
    let m = accepted_m("u1_f2_move", &done);
    assert!(m.contains("using namespace acme;\nusing namespace cl;"), "{m}");
}

/// Review-245 probe s6 (and t3): a directive outside the root (`namespace w`)
/// nominates `legacy`, every unit it reaches moves, but a read-only header still
/// opens `legacy` (a dependency's declaration): the image still declares `legacy`,
/// so the directive must still name it. A stayer's view declared before the
/// directive rules out `retarget` (`spec/migrate.md` §2.2 U1): it is paired.
/// Retargeted, verify rejects the image (`using_directive does not name legacy`).
#[test]
fn u1_stayer_view_before_directive_pairs_not_retargets() {
    let files = [
        ("dep/keep.h", "#pragma once\nnamespace legacy { int dep_anchor(); }\n"),
        (
            "m.cpp",
            "#include \"dep/keep.h\"\nint f(long) { return 2; }\n\
             namespace legacy { inline int f(int) { return 1; } inline int g() { return 0; } }\n\
             namespace w {\nusing namespace legacy;\n}\n\
             int main() { using namespace w; return f(0) + legacy::g() - 1; }\n",
        ),
    ];
    let done = rq_case("u1_s6", &files, &["m.cpp"]);
    let m = accepted_m("u1_s6", &done);
    assert!(m.contains("using namespace legacy; using namespace ::acme;\n"), "{m}");
    // WP-405: under the paired directive Kiln refuses the relative leader
    // (`qualifier_unstable`), so the name goes rooted.
    assert!(m.contains("return f(0) + ::acme::g() - 1;"), "{m}");
}
