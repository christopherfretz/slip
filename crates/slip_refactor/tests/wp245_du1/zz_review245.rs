//! Review 245 probes (zz): DU-1's capture(F) in the reference render.

use super::*;

/// The `render_wp245_capture_collision` shape, with the capturing `E` arriving in `acme`
/// through a directive instead of being declared there: `acme` (the destination, already
/// populated) holds `using namespace ::other;`, so once `N` moves into `acme` with its
/// `using namespace ::ext;`, unqualified `E` in `N` meets both `ext::E` and `other::E`
/// at the global namespace ([namespace.udir]/2) and is ambiguous (clang 19: `reference
/// to 'E' is ambiguous`). Design 09 R5 (c1) builds capture(F) from the destination's
/// closure "with directives followed", so `E` is in capture(F) and DU-1 answers R4
/// `::ext::E`; the render's `dest` set lists only declarations in namespaces under the
/// destination, so it keeps `E`.
fn x_h() -> &'static str {
    "#pragma once\n\
     namespace ext { struct E { int e; }; }\n\
     namespace other { struct E { int z; }; }\n\
     namespace acme { using namespace ::other; }\n\
     namespace legacy {\n\
     struct M { int m; };\n\
     namespace in { struct S { int s; }; }\n\
     using namespace ::ext; struct N { int n; E y{}; };\n\
     }\n"
}

const M_CPP: &str = "#include \"x.h\"\n\
     int cap() { return $(legacy::N){}.y.e; }\n\
     int use() { return $(legacy::M){1}.m + $(legacy::in::S){}.s + $(legacy::N){3}.n; }\n";

/// The decision alone (no render, no clang).
#[test]
fn zz_render_review245_capture_through_destination_directive_decision() {
    let r = converge(
        "zz_review245_capture_dir_d",
        &[("x.h", x_h()), ("m.cpp", M_CPP)],
        &one("m.cpp"),
        "stay legacy::in::S\n",
    );
    assert!(r.stays("legacy::in::S") && !r.stays("legacy::N"), "{}", r.summary());
    wp245_du1::assert_du(&r, "x.h", &[("E", "R4 ::ext::E")]);
}

/// The whole render case: converge, render, clang 19 pre and post.
#[test]
fn zz_render_review245_capture_through_destination_directive() {
    let r = run(
        "zz_review245_capture_dir",
        &[("x.h", x_h()), ("m.cpp", M_CPP)],
        &one("m.cpp"),
        "stay legacy::in::S\n",
    );
    wp245_du1::assert_du(&r, "x.h", &[("E", "R4 ::ext::E")]);
}

/// Review 245 N (the chain condition, stricter than 232r §3.4): Kiln's path lets Di+1
/// inhabit an inline namespace of the namespace Di nominates ([namespace.udir]/4, Kiln
/// `spec/ast.md` §18.16.4). Here `hub`'s directive is written in `hub::v1` (inline), every
/// link is above the root and the use stays: lookup is unchanged, so DU-1 keeps `E`. The
/// harness compares Di's nominee with Di+1's scope by name, so `hub` vs `hub::v1` breaks
/// the chain and `E` is requalified needlessly (R4: right, but a needless edit; `Split`, a
/// refusal, for an operator or a macro-written use).
#[test]
fn zz_render_review245_chain_through_inline_namespace_kept() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace hub { inline namespace v1 { using namespace ::ext; } }\n\
             namespace legacy {\n\
             struct M { int m; };\n\
             namespace in { using namespace ::hub; struct S { E x; int s; }; }\n\
             struct N { int n; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::M){1}.m + $(legacy::in::S){}.s + $(legacy::N){3}.n; }\n";
    let r = converge(
        "zz_review245_inline_chain",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::in::S\n",
    );
    wp245_du1::assert_du(&r, "x.h", &[("E", "Keep")]);
}
