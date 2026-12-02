// Review-232 probes (not for merge). Included at the end of `relocate_render.rs`.
// Each `run()` renders, compiles pre/post with clang 19 and, under
// `relocate_render_verify`, runs `slip verify` (an unpinned rejection fails the case).

/// Q2: two textually identical using-directives in two `namespace legacy` blocks; the
/// first block stays whole (`stay legacy::S`), the second moves. Content keys collide
/// (same parent, same content), so the kept export's `K` also names the moving one.
#[test]
fn zz232_collision_udir_split_blocks() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { using namespace ::ext; struct S { E x; }; }\n\
             namespace legacy { using namespace ::ext; struct M { E y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){{2}}.y.e; }\n";
    let r = run("zz232_coll_udir", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    assert!(r.stays("legacy::S") && !r.stays("legacy::M"), "{}", r.summary());
}

/// Q2 variant: identical `static_assert`s (also exported by `unnamed_content_key`).
#[test]
fn zz232_collision_static_assert_split_blocks() {
    let x = "#pragma once\n\
             namespace legacy { static_assert(sizeof(int) >= 2); struct S { int x; }; }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); struct M { int y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.x + $(legacy::M){2}.y; }\n";
    let r = run("zz232_coll_sa", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    assert!(r.stays("legacy::S") && !r.stays("legacy::M"), "{}", r.summary());
}

/// Q2 variant inside one `Mixed` block: a macro writes the same directive twice, once in
/// the stayer run, once with a mover.
#[test]
fn zz232_collision_macro_udir_mixed() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy {\n\
             #define MM(n) using namespace ::ext; struct n { E x; }\n\
             MM(S);\n\
             MM(T);\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::T){{2}}.x.e; }\n";
    let r = run("zz232_coll_macro", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    assert!(r.stays("legacy::S") && !r.stays("legacy::T"), "{}", r.summary());
}

/// Q2 (anonymous-union object keys): two anonymous unions in one namespace, one stays,
/// one moves. Do the two unnamed objects share a key?
#[test]
fn zz232_two_anon_unions_split() {
    let x = "#pragma once\n\
             namespace legacy {\n\
             static union { int ua; float fa; };\n\
             struct Gap { int g; };\n\
             static union { int ub; float fb; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::ua) + $(legacy::ub) + $(legacy::Gap){3}.g; }\n";
    let r = run("zz232_two_au", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::ua\n");
    assert!(r.stays("legacy::ua") && !r.stays("legacy::ub"), "{}", r.summary());
}

/// Q3: a `Mixed` root holding a nested opening whose only content is a staying anonymous
/// union, and a nested opening holding only a using-directive (0 named stayers).
#[test]
fn zz232_nested_mixed_only_unnamed() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy {\n\
             struct S { int s; };\n\
             namespace sub { using namespace ::ext; }\n\
             inline int mv() { return 1; }\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::mv)(); }\n";
    let r = run("zz232_nested_only_udir", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    assert!(r.stays("legacy::S") && !r.stays("legacy::mv()"), "{}", r.summary());
}

/// Q4: R2(b) "keep" without the capture test. A dependency already declares
/// `acme::sub::f(double)`. Pre: `legacy::sub::g` calls `f(1)` = `legacy::f(int)` (1).
/// Everything moves. Kept unqualified, `f(1)` in `acme::sub` finds `acme::sub::f(double)`
/// (2): a wrong image that compiles. Requalified (`::acme::f(1)`) it would be right.
#[test]
fn zz232_r2b_keep_captured_by_destination() {
    let dep = "#pragma once\n\
               namespace acme { namespace sub { constexpr int f(double) { return 2; } } }\n";
    let x = "#pragma once\n\
             #include \"dep/acme.h\"\n\
             namespace legacy {\n\
             constexpr int f(int) { return 1; }\n\
             namespace sub { constexpr int g() { return $(f|legacy::f)(1); } }\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::sub::g)(); }\n";
    let r = run("zz232_r2b_capture", &[("dep/acme.h", dep), ("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
    let post = std::fs::read_to_string(r.fx.tree.root().join("zz_post/x.h")).unwrap();
    eprintln!("zz232_r2b_capture post x.h:\n{post}");
}

/// Q4: hiding declaration between the mark and the target, both stay; and a mark in an
/// inline namespace.
#[test]
fn zz232_r2b_keep_inline_and_hiding() {
    let x = "#pragma once\n\
             namespace legacy {\n\
             constexpr int f(int) { return 1; }\n\
             inline namespace v1 { constexpr int h(int) { return 3; } \
             constexpr int k() { return $(f|legacy::f)(1); } }\n\
             namespace sub { constexpr int f(double) { return 2; } \
             constexpr int g() { return $(f|legacy::sub::f)(1); } }\n\
             struct Mv { int m; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::sub::g)() + $(legacy::k)() + $(legacy::Mv){1}.m; }\n";
    let r = run(
        "zz232_r2b_inline_hiding",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::f\nstay legacy::sub::f\nstay legacy::sub::g\nstay legacy::v1::k\n",
    );
    let post = std::fs::read_to_string(r.fx.tree.root().join("zz_post/x.h")).unwrap();
    eprintln!("zz232_r2b_inline_hiding post x.h:\n{post}");
}

/// Q4: ADL-only call kept unqualified while its context moves and the callee stays.
#[test]
fn zz232_r2b_adl_only() {
    let x = "#pragma once\n\
             namespace legacy {\n\
             namespace d { struct T {}; constexpr int h(T) { return 1; } }\n\
             namespace sub { constexpr int g() { return $(h|legacy::d::h)($(d::T|legacy::d::T){}); } }\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::sub::g)(); }\n";
    let r = run("zz232_r2b_adl", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::d::h\nstay legacy::d::T\n");
    let post = std::fs::read_to_string(r.fx.tree.root().join("zz_post/x.h")).unwrap();
    eprintln!("zz232_r2b_adl post x.h:\n{post}");
}

/// Q5: U1 with two preceding directives.
#[test]
fn zz232_u1_two_directives() {
    let x = "#pragma once\nnamespace legacy {\n\
             namespace hub1 { namespace inner1 { struct D1 { int d; }; } }\n\
             namespace hub2 { namespace inner2 { struct D2 { int d; }; } }\n\
             using namespace hub1;\n\
             using namespace hub2;\n\
             #define M(n) using namespace inner2; struct n { int v; }\n\
             M(A);\n\
             struct K { int k; };\n}\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::A){1}.v + $(legacy::hub2::inner2::D2){2}.d \
             + $(legacy::hub1::inner1::D1){3}.d + $(legacy::K){4}.k; }\n";
    let r = run("zz232_u1_two", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::A\n");
    eprintln!("{}", r.summary());
}

/// Q5: U1 through a transitive directive (`inner` is found through `using namespace
/// hub2;`, whose namespace nominates `hub`).
#[test]
fn zz232_u1_transitive() {
    let x = "#pragma once\nnamespace legacy {\n\
             namespace hub { namespace inner { struct D { int d; }; } }\n\
             namespace hub2 { using namespace hub; }\n\
             using namespace hub2;\n\
             #define M(n) using namespace inner; struct n { int v; }\n\
             M(A);\n\
             struct K { int k; };\n}\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::A){1}.v + $(legacy::hub::inner::D){2}.d \
             + $(legacy::K){4}.k; }\n";
    let r = run("zz232_u1_trans", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::A\n");
    eprintln!("{}", r.summary());
}

/// Q5: U1 with the directive in an enclosing block (the stayer run is in `legacy::sub`).
#[test]
fn zz232_u1_enclosing_block() {
    let x = "#pragma once\nnamespace legacy {\n\
             namespace hub { namespace inner { struct D { int d; }; } }\n\
             using namespace hub;\n\
             namespace sub {\n\
             #define M(n) using namespace inner; struct n { int v; }\n\
             M(A);\n\
             struct K { int k; };\n}\n}\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::sub::A){1}.v + $(legacy::hub::inner::D){2}.d \
             + $(legacy::sub::K){4}.k; }\n";
    let r = run("zz232_u1_encl", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::sub::A\n");
    eprintln!("{}", r.summary());
}
