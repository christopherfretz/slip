// Review-232b probes (not for merge). Included at the end of `relocate_render.rs`.
// Under `relocate_render_verify` every `run()` also runs `slip verify`.

// ---- Q1: the U4 friend keep ----

/// Q1a: an unqualified friend function template SPECIALIZATION (`g<>`, a
/// `FriendFormKind::Specialization` row, `qualifier: None`) is found by ORDINARY lookup
/// ([temp.friend]/1.3). After the move, lookup from `acme::inner::C` finds the dependency's
/// `acme::inner::g` first, so the kept spelling befriends the wrong template. clang 19:
/// pre returns 1, post returns 3 (the `requires { u.p; }` access check flips).
#[test]
fn zz232b_friend_spec_captured_by_destination() {
    let dep = "#pragma once\n\
               namespace acme { namespace inner { template <class U> constexpr int g(U) { return 2; } } }\n";
    let x = "#pragma once\n\
             #include \"dep/acme.h\"\n\
             namespace legacy {\n\
             template <class U> constexpr int g(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }\n\
             namespace inner {\n\
             struct C { friend constexpr int $(g|legacy::g)<>(C); private: int p = 1; };\n\
             }\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::g)($(legacy::inner::C){}); }\n";
    let r = run("zz232b_friend_cap", &[("dep/acme.h", dep), ("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
    let post = std::fs::read_to_string(r.fx.tree.root().join("zz_post/x.h")).unwrap();
    assert!(!post.contains("int g<>(C)"), "kept a capturable friend spelling:\n{post}");
}

/// Q1a, the same with a `static_assert` that proves the meaning in the image.
#[test]
fn zz232b_friend_spec_captured_static_assert() {
    let dep = "#pragma once\n\
               namespace acme { namespace inner { template <class U> constexpr int g(U) { return 2; } } }\n";
    let x = "#pragma once\n\
             #include \"dep/acme.h\"\n\
             namespace legacy {\n\
             template <class U> constexpr int g(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }\n\
             namespace inner {\n\
             struct C { friend constexpr int $(g|legacy::g)<>(C); private: int p = 1; };\n\
             }\n\
             }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::g)($(legacy::inner::C){}) == 1);\n";
    run("zz232b_friend_cap_sa", &[("dep/acme.h", dep), ("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
}

/// Q1b: the same capture with the friend in a class template (DEPENDENT row).
#[test]
fn zz232b_friend_spec_in_class_template_captured() {
    let dep = "#pragma once\n\
               namespace acme { namespace inner { template <class U> constexpr int g(U) { return 2; } } }\n";
    let x = "#pragma once\n\
             #include \"dep/acme.h\"\n\
             namespace legacy {\n\
             template <class U> constexpr int g(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }\n\
             namespace inner {\n\
             template <class T> struct C { friend constexpr int $(g|legacy::g)<>(C); private: T p = 1; };\n\
             }\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::g)($(legacy::inner::C)<int>{}); }\n";
    let r = run("zz232b_friend_tmpl_cap", &[("dep/acme.h", dep), ("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
    let post = std::fs::read_to_string(r.fx.tree.root().join("zz_post/x.h")).unwrap();
    assert!(!post.contains("int g<>(C)"), "kept a capturable friend spelling:\n{post}");
}

/// Q1c: a friend declared through a macro argument (macro `name_loc`): not kept.
#[test]
fn zz232b_friend_in_macro() {
    let x = "#pragma once\n\
             #define BEFRIEND(n) friend constexpr int n<>(C);\n\
             namespace legacy {\n\
             template <class U> constexpr int g(U u) { return u.p; }\n\
             struct C { BEFRIEND($(g|legacy::g)) private: int p = 1; };\n\
             struct Other {};\n\
             }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::g)($(legacy::C){}) == 1);\n\
             $(legacy::Other) go;\n";
    run("zz232b_friend_macro", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
}

/// Q1d: an unqualified friend function template (no template-id: no `FriendForm` row),
/// both sides move.
#[test]
fn zz232b_friend_function_template() {
    let x = "#pragma once\n\
             namespace legacy {\n\
             template <class U> constexpr int h(U u);\n\
             struct C { template <class U> friend constexpr int $(h|legacy::h)(U); private: int p = 1; };\n\
             template <class U> constexpr int h(U u) { return u.p; }\n\
             }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::h)($(legacy::C){}) == 1);\n";
    run("zz232b_friend_fntmpl", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
}

/// Q1 control: the class stays, the friend target moves (ctx_moved != moved): respelled.
#[test]
fn zz232b_friend_spec_split() {
    let x = "#pragma once\n\
             namespace legacy {\n\
             template <class U> constexpr int g(U u) { return u.p; }\n\
             struct C { friend constexpr int $(g|legacy::g)<>(C); private: int p = 1; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::g)($(legacy::C){}) == 1);\n";
    run("zz232b_friend_split", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::C\n");
}

// ---- Q2: content-key collisions ----

/// Q2a: three copies across three files, one stays, two move.
#[test]
fn zz232b_three_files() {
    let e = "#pragma once\nnamespace ext { struct E { int e; }; }\n";
    let a = "#pragma once\n#include \"e.h\"\nnamespace legacy { using namespace ::ext; struct S { E x; }; }\n";
    let b = "#pragma once\n#include \"e.h\"\nnamespace legacy { using namespace ::ext; struct M { E y; }; }\n";
    let c = "#pragma once\n#include \"e.h\"\nnamespace legacy { using namespace ::ext; struct N { E z; }; }\n";
    let m = "#include \"a.h\"\n#include \"b.h\"\n#include \"c.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){{2}}.y.e + $(legacy::N){{3}}.z.e; }\n";
    let r = run(
        "zz232b_three_files",
        &[("e.h", e), ("a.h", a), ("b.h", b), ("c.h", c), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    assert!(r.stays("legacy::S"), "{}", r.summary());
}

/// Q2b: a mix of `static_assert`, `asm` (in `extern "C++"`) and a using-directive.
#[test]
fn zz232b_mix() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); using namespace ::ext; struct S { E x; }; }\n\
             namespace legacy { extern \"C++\" { asm(\"\"); } struct T { int t; }; }\n\
             namespace legacy { extern \"C++\" { asm(\"\"); } using namespace ::ext; struct M { E y; }; }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); struct N { int n; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::T){2}.t + $(legacy::M){{3}}.y.e + $(legacy::N){4}.n; }\n";
    let r = run("zz232b_mix", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\nstay legacy::T\n");
    assert!(r.stays("legacy::S") && r.stays("legacy::T"), "{}", r.summary());
}

/// Q2c: nested inline namespaces: both copies in `legacy::v1`.
#[test]
fn zz232b_inline_ns() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { inline namespace v1 { using namespace ::ext; struct S { E x; }; } }\n\
             namespace legacy { inline namespace v1 { using namespace ::ext; struct M { E y; }; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){{2}}.y.e; }\n";
    let r = run("zz232b_inline_ns", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::v1::S\n");
    assert!(r.stays("legacy::S"), "{}", r.summary());
}

/// Q2c': one copy in the inline namespace, one directly in `legacy` (different parents).
#[test]
fn zz232b_inline_vs_outer() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { inline namespace v1 { using namespace ::ext; struct S { E x; }; } }\n\
             namespace legacy { using namespace ::ext; struct M { E y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){{2}}.y.e; }\n";
    let r = run("zz232b_inline_outer", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::v1::S\n");
    assert!(r.stays("legacy::S") && !r.stays("legacy::M"), "{}", r.summary());
}

/// Q2d: macro-written copies across blocks.
#[test]
fn zz232b_macro_copies() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             #define UX using namespace ::ext;\n\
             namespace legacy { UX struct S { E x; }; }\n\
             namespace legacy { UX struct M { E y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){{2}}.y.e; }\n";
    let r = run("zz232b_macro_copies", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    assert!(r.stays("legacy::S"), "{}", r.summary());
}

/// Q2 N (over-refusal): a big moving block with the same directive as a staying block
/// pins every mover of the block.
#[test]
fn zz232b_over_refusal() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { using namespace ::ext; struct S { E x; }; }\n\
             namespace legacy { using namespace ::ext; struct M { E y; }; struct N { int n; }; inline int f() { return 1; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){{2}}.y.e + $(legacy::N){3}.n + $(legacy::f)(); }\n";
    let r = run("zz232b_over", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    assert!(!r.stays("legacy::N") && !r.stays("legacy::f()"), "over-refusal: {}", r.summary());
}

/// Q2 (empty-mover root kept whole): control, no staying copy: the directive-only block
/// moves and `M` (unmarked `E`) keeps finding `ext::E` in `acme`.
#[test]
fn zz232b_empty_root_control() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { struct S { int s; }; }\n\
             namespace legacy { using namespace ::ext; }\n\
             namespace legacy { struct M { E y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){{2}}.y.e; }\n";
    let r = run("zz232b_empty_ctl", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    assert!(r.stays("legacy::S") && !r.stays("legacy::M"), "{}", r.summary());
}

/// Q2 (empty-mover root kept whole): with a staying copy, the directive-only block is kept
/// whole (no refusal), so `acme` gets no directive.
#[test]
fn zz232b_empty_root_kept() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { using namespace ::ext; struct S { int s; }; }\n\
             namespace legacy { using namespace ::ext; }\n\
             namespace legacy { struct M { E y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){{2}}.y.e; }\n";
    let r = run("zz232b_empty_kept", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    assert!(r.stays("legacy::S") && !r.stays("legacy::M"), "{}", r.summary());
}

/// Q2/Q3: a nested opening whose members all stay, inside a `Mixed` root: does its
/// directive count as staying (exported) or as moving?
#[test]
fn zz232b_nested_allstayers_in_mixed() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy {\n\
             struct M { int m; };\n\
             namespace in { using namespace ::ext; struct S { E x; }; }\n\
             struct N { int n; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::M){1}.m + $(legacy::in::S){{2}}.x.e + $(legacy::N){3}.n; }\n";
    let r = run("zz232b_nested_as", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::in::S\n");
    assert!(r.stays("legacy::in::S") && !r.stays("legacy::M"), "{}", r.summary());
}

/// Same, with a second copy of the nested directive in a moving block (collision with a
/// nested-in-Mixed stayer).
#[test]
fn zz232b_nested_allstayers_in_mixed_copy() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy {\n\
             struct M { int m; };\n\
             namespace in { using namespace ::ext; struct S { E x; }; }\n\
             struct N { int n; };\n\
             }\n\
             namespace legacy { namespace in { using namespace ::ext; struct T { E y; }; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::M){1}.m + $(legacy::in::S){{2}}.x.e + $(legacy::N){3}.n \
             + $(legacy::in::T){{4}}.y.e; }\n";
    let r = run("zz232b_nested_as_copy", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::in::S\n");
    assert!(r.stays("legacy::in::S") && !r.stays("legacy::M"), "{}", r.summary());
}

/// Q2 (empty-mover root kept whole) where the post image COMPILES with another meaning:
/// `k` moves to `acme`; without the directive in `acme`, `h(1)` picks `::h(long)` (2)
/// instead of `ext::h(int)` (1). Control: `zz232b_empty_root_overload_control`.
#[test]
fn zz232b_empty_root_overload() {
    let x = "#pragma once\n\
             namespace ext { constexpr int h(int) { return 1; } }\n\
             constexpr int h(long) { return 2; }\n\
             namespace legacy { using namespace ::ext; struct S { int s; }; }\n\
             namespace legacy { using namespace ::ext; }\n\
             namespace legacy { constexpr int k() { return h(1); } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::k)(); }\n";
    let r = run("zz232b_empty_ovl", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    assert!(r.stays("legacy::S") && !r.stays("legacy::k()"), "{}", r.summary());
}

#[test]
fn zz232b_empty_root_overload_control() {
    let x = "#pragma once\n\
             namespace ext { constexpr int h(int) { return 1; } }\n\
             constexpr int h(long) { return 2; }\n\
             namespace legacy { struct S { int s; }; }\n\
             namespace legacy { using namespace ::ext; }\n\
             namespace legacy { constexpr int k() { return h(1); } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::k)(); }\n";
    let r = run("zz232b_empty_ovl_ctl", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    assert!(r.stays("legacy::S") && !r.stays("legacy::k()"), "{}", r.summary());
}

/// Q2: a read-only (dependency) copy of the directive in `legacy`, an owned copy moving.
#[test]
fn zz232b_readonly_copy() {
    let dep = "#pragma once\n\
               namespace ext { struct E { int e; }; }\n\
               namespace legacy { using namespace ::ext; }\n";
    let x = "#pragma once\n\
             #include \"dep/old.h\"\n\
             namespace legacy { using namespace ::ext; struct M { E y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::M){{2}}.y.e; }\n";
    let r = run("zz232b_ro_copy", &[("dep/old.h", dep), ("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
    assert!(!r.stays("legacy::M"), "{}", r.summary());
}

/// Q2: a read-only copy, and an owned copy in a STAYING block plus one in a moving block.
#[test]
fn zz232b_readonly_copy_split() {
    let dep = "#pragma once\n\
               namespace ext { struct E { int e; }; }\n\
               namespace legacy { using namespace ::ext; }\n";
    let x = "#pragma once\n\
             #include \"dep/old.h\"\n\
             namespace legacy { using namespace ::ext; struct S { E x; }; }\n\
             namespace legacy { struct M { int y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){2}.y; }\n";
    let r = run("zz232b_ro_split", &[("dep/old.h", dep), ("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    assert!(r.stays("legacy::S") && !r.stays("legacy::M"), "{}", r.summary());
}
