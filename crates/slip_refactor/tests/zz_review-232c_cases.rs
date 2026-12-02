//! Re-check c of WP-232 fix round 2 (zz probes, not for merge).

use super::*;

/// Compile + run `int main() { return <expr>; }` with `#include "<inc>"` against the pre
/// and the post image; the exit codes (Err: diagnostic).
fn zzc_exit(done: &Done, inc: &str, expr: &str) -> [Result<i32, String>; 2] {
    let cc = compiler().expect("clang++-19");
    let root = done.fx.tree.root();
    ["zz_pre", "zz_post"].map(|img| {
        let dir = root.join(img);
        let src = dir.join("zzc_checker.cpp");
        std::fs::write(&src, format!("#include \"{inc}\"\nint main() {{ return {expr}; }}\n"))
            .unwrap();
        let exe = dir.join("zzc_checker.out");
        let o = std::process::Command::new(&cc)
            .args(["-std=c++20", "-Wno-everything"])
            .arg(format!("-I{}", dir.display()))
            .arg(format!("-I{}/dep", dir.display()))
            .arg(&src)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        if !o.status.success() {
            return Err(String::from_utf8_lossy(&o.stderr)
                .lines()
                .take(3)
                .collect::<Vec<_>>()
                .join(" / "));
        }
        Ok(std::process::Command::new(&exe).status().unwrap().code().unwrap_or(-1))
    })
}

fn zzc_report(tag: &str, r: &Done, inc: &str, expr: &str) -> [Result<i32, String>; 2] {
    let ex = zzc_exit(r, inc, expr);
    let mut posts = String::new();
    for (rel, _, _) in &r.fx.sources {
        posts.push_str(&format!("--- {rel}\n{}", post_of(r, rel)));
    }
    eprintln!("zzc {tag}: `{expr}`: pre {:?} post {:?}\n{posts}\n{}", ex[0], ex[1], r.summary());
    ex
}

// ---------------------------------------------------------------------------------------
// Q2 (class DU): a content_key_split pin that flips a directive in ANOTHER root.

const ZZC_DU_X: &str = "#pragma once\n\
    namespace ext { constexpr int h(int) { return 1; } }\n\
    constexpr int h(long) { return 2; }\n\
    namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
    namespace legacy { static_assert(sizeof(int) >= 2); struct M; }\n\
    namespace legacy { using namespace ::ext; struct M { int m; }; }\n\
    namespace legacy { constexpr int k() { return h(1); } }\n";

/// A `static_assert` collision (no directive in its root) pins `M` (root movers); `M`'s
/// definition is in a root that holds a using-directive, which the pin now keeps in
/// `legacy`, while `k` (third block, uses the directive) moves. Rule C says the fold
/// may not change a directive's side to settle a collision.
#[test]
fn zz232c_du_cross_root_pin() {
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m + $(legacy::k)(); }\n";
    let r = run("zz232c_du_cross_root_pin", &[("x.h", ZZC_DU_X), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    let ex = zzc_report("zz232c_du_cross_root_pin", &r, "m.cpp", "use()");
    eprintln!("rounds: {:?}", r.rounds);
    let _ = ex;
}

/// The same, with the constexpr check in the user TU (the post image then does not
/// compile if the pin flipped the directive).
#[test]
fn zz232c_du_cross_root_pin_static_assert() {
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::k)() == 1);\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m; }\n";
    let _ = run(
        "zz232c_du_cross_root_pin_sa",
        &[("x.h", ZZC_DU_X), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
}

/// Two files: the directive root of `M` is in another header.
#[test]
fn zz232c_du_cross_root_pin_two_files() {
    let x = "#pragma once\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); struct M; }\n";
    let y = "#pragma once\n#include \"x.h\"\n\
             namespace ext { constexpr int h(int) { return 1; } }\n\
             constexpr int h(long) { return 2; }\n\
             namespace legacy { using namespace ::ext; struct M { int m; }; }\n\
             namespace legacy { constexpr int k() { return h(1); } }\n";
    let m = "#include \"y.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m + $(legacy::k)(); }\n";
    let r = run(
        "zz232c_du_cross_root_pin_2f",
        &[("x.h", x), ("y.h", y), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    let _ = zzc_report("zz232c_du_cross_root_pin_2f", &r, "m.cpp", "use()");
}

/// Through S7: the collision root holds a primary template, the directive root its
/// explicit specialisation.
#[test]
fn zz232c_du_cross_root_pin_s7() {
    let x = "#pragma once\n\
             namespace ext { constexpr int h(int) { return 1; } }\n\
             constexpr int h(long) { return 2; }\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); template <class T> struct T1 { int t; }; }\n\
             namespace legacy { using namespace ::ext; template <> struct T1<int> { int u; }; }\n\
             namespace legacy { constexpr int k() { return h(1); } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::T1)<int>{2}.u + $(legacy::T1)<long>{3}.t + $(legacy::k)(); }\n";
    let r = run("zz232c_du_s7", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    let _ = zzc_report("zz232c_du_s7", &r, "m.cpp", "use()");
}

/// Span-mover pin: a macro writes the colliding `static_assert` and `N`; `N` is
/// redeclared in a root with a directive.
#[test]
fn zz232c_du_cross_root_span_pin() {
    let x = "#pragma once\n\
             namespace ext { constexpr int h(int) { return 1; } }\n\
             constexpr int h(long) { return 2; }\n\
             #define SA(n) static_assert(sizeof(int) >= 2); struct n\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
             namespace legacy { SA(N); struct Other { int o; }; }\n\
             namespace legacy { using namespace ::ext; struct N { int n; }; }\n\
             namespace legacy { constexpr int k() { return h(1); } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::N){2}.n + $(legacy::Other){3}.o + $(legacy::k)(); }\n";
    let r = run("zz232c_du_span", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    let _ = zzc_report("zz232c_du_span", &r, "m.cpp", "use()");
}

/// Control: clause 2 holds (no directive anywhere): the non-directive pin path still
/// converges and verifies.
#[test]
fn zz232c_du_cross_root_control_no_directive() {
    let x = "#pragma once\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); struct M; }\n\
             namespace legacy { struct M { int m; }; }\n\
             namespace legacy { constexpr int k() { return 1; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m + $(legacy::k)(); }\n";
    let r = run("zz232c_du_ctl", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    assert!(r.stays("legacy::M") && !r.stays("legacy::k()"), "{}", r.summary());
}

/// KeepRoot path then a third block: a root with no mover holding only the moving copy
/// of a static_assert is kept whole; nothing else may change.
#[test]
fn zz232c_keep_root_static_assert_only() {
    let x = "#pragma once\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); }\n\
             namespace legacy { constexpr int k() { return 1; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::k)(); }\n";
    let r = run("zz232c_keep_root", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    eprintln!("{}", r.summary());
}

/// A static_assert collision whose moving copy sits in a nested opening that is
/// AllStayers inside a Mixed root (side read for nested openings).
#[test]
fn zz232c_nested_allstayers_in_mixed_static_assert() {
    let x = "#pragma once\n\
             namespace legacy { namespace in { static_assert(sizeof(int) >= 2); struct S { int s; }; } struct M { int m; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::in::S){1}.s + $(legacy::M){2}.m; }\n";
    let r = run("zz232c_nested_as_sa", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::in::S\n");
    eprintln!("blocks {:?}\nkept {:?}", r.blocks("x.h"), r.out.stay_set.kept);
}

// ---------------------------------------------------------------------------------------
// Q3: TU-local units.

/// A TU-local directive written by an `#include` inside the unnamed namespace: the unit's
/// file is not the opening's; the extract must fail closed (`unnamed_scope`).
#[test]
fn zz232c_tu_local_include_in_unnamed() {
    let u = "#pragma once\nnamespace ext { struct E { int e; }; }\n";
    let inc = "using namespace ::ext;\n";
    let x = "#pragma once\n#include \"u.h\"\n\
             namespace legacy { namespace {\n#include \"inner.inc\"\n} struct S { E x; }; }\n\
             namespace legacy { struct M { int m; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){2}.m; }\n";
    let files = [("u.h", u), ("inner.inc", inc), ("x.h", x), ("m.cpp", m)];
    let res = std::panic::catch_unwind(|| {
        run("zz232c_tu_inc", &files, &one("m.cpp"), "stay legacy::S\n");
    });
    eprintln!("zz232c_tu_inc: {:?}", res.as_ref().err().and_then(|e| e.downcast_ref::<String>()));
}

/// An anonymous union in an unnamed namespace (TU-local), in a header used by two TUs,
/// staying while a sibling moves.
#[test]
fn zz232c_tu_local_anon_union_two_tus() {
    let x = "#pragma once\n\
             namespace legacy { static union { int au; float af; }; struct S { int s; }; }\n\
             namespace legacy { inline int mv() { return 3; } }\n";
    let a = "#include \"x.h\"\nint a() { return legacy::au + $(legacy::S){1}.s; }\n";
    let b = "#include \"x.h\"\nint b() { return legacy::au + $(legacy::mv)(); }\n";
    let mm = "int a();\nint b();\nint main() { return a() + b() == 4 ? 0 : 1; }\n";
    let obs: [(&str, &[&str]); 3] = [("a.cpp", &[]), ("b.cpp", &[]), ("m.cpp", &[])];
    let r = run(
        "zz232c_tu_au2",
        &[("x.h", x), ("a.cpp", a), ("b.cpp", b), ("m.cpp", mm)],
        &obs,
        "stay legacy::S\nstay legacy::au\n",
    );
    eprintln!("kept {:?} local {:?}\n{}", r.out.stay_set.kept, r.out.stay_set.local_kept, r.summary());
    link_run("zz232c_tu_au2", &r, &["a.cpp", "b.cpp", "m.cpp"]);
}

/// A TU-local static_assert collision in ONE file (non-directive): pin path, verifies.
#[test]
fn zz232c_tu_local_static_assert_one_file_pins() {
    let x = "#pragma once\n\
             namespace legacy { namespace { static_assert(sizeof(int) >= 2); } struct S { int s; }; }\n\
             namespace legacy { namespace { static_assert(sizeof(int) >= 2); } struct M { int m; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m; }\n";
    let r = run("zz232c_tu_sa1", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    eprintln!("rounds {:?}\n{}", r.rounds, r.summary());
}

/// A TU-local directive in a header seen by two TUs (one copy): one unit; it moves with
/// its block.
#[test]
fn zz232c_tu_local_directive_header_two_tus() {
    let u = "#pragma once\nnamespace ext { struct E { int e; }; }\n";
    let x = "#pragma once\n#include \"u.h\"\n\
             namespace legacy { namespace { using namespace ::ext; } struct M { E y; }; }\n\
             namespace legacy { struct S { int s; }; }\n";
    let a = "#include \"x.h\"\nint a() { return $(legacy::M){{1}}.y.e + $(legacy::S){1}.s; }\n";
    let b = "#include \"x.h\"\nint b() { return $(legacy::M){{2}}.y.e; }\n";
    let mm = "int a();\nint b();\nint main() { return a() + b() == 4 ? 0 : 1; }\n";
    let obs: [(&str, &[&str]); 3] = [("a.cpp", &[]), ("b.cpp", &[]), ("m.cpp", &[])];
    let r = run(
        "zz232c_tu_hdr2",
        &[("u.h", u), ("x.h", x), ("a.cpp", a), ("b.cpp", b), ("m.cpp", mm)],
        &obs,
        "stay legacy::S\n",
    );
    link_run("zz232c_tu_hdr2", &r, &["a.cpp", "b.cpp", "m.cpp"]);
}

// ---------------------------------------------------------------------------------------
// Q1 (class A): friends bound through a using-declaration / using-directive in N.

const ZZC_PEEK: &str = "static constexpr int peek(auto t) { return requires { t.p; } ? 1 : 3; }";

fn zzc_friend(tag: &str, decl: &str, friend: &str, policy: &str) -> Done {
    let x = format!(
        "#pragma once\n\
         namespace legacy {{\n\
         namespace impl {{ template <class T> struct X {{ {ZZC_PEEK} }}; struct Y {{ {ZZC_PEEK} }}; }}\n\
         {decl}\n\
         struct C {{ {friend} private: int p = 1; }};\n\
         }}\n"
    );
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::impl::X)<int>::peek($(legacy::C){}) + $(legacy::impl::Y)::peek($(legacy::C){}); }\n";
    let r = run(tag, &[("x.h", &x), ("m.cpp", m)], &one("m.cpp"), policy);
    eprintln!("zzc {tag} post:\n{}\n{}", post_of(&r, "x.h"), r.summary());
    r
}

#[test]
fn zz232c_friend_tmpl_via_udecl() {
    for (t, pol) in [("all", ""), ("stay_c", "stay legacy::C\n"), ("stay_x", "stay legacy::impl::X\n")] {
        let r = zzc_friend(
            &format!("zz232c_ft_udecl_{t}"),
            "using $(impl::X|legacy::impl::X); using $(impl::Y|legacy::impl::Y);",
            "template <class T> friend struct $(X|legacy::impl::X); friend class $(Y|legacy::impl::Y);",
            pol,
        );
        let ex = zzc_report(&format!("zz232c_ft_udecl_{t}"), &r, "m.cpp", "use()");
        let _ = ex;
    }
}

#[test]
fn zz232c_friend_tmpl_via_udir() {
    for (t, pol) in [("all", ""), ("stay_c", "stay legacy::C\n"), ("stay_x", "stay legacy::impl::X\n")] {
        let r = zzc_friend(
            &format!("zz232c_ft_udir_{t}"),
            "using namespace impl;",
            "template <class T> friend struct $(X|legacy::impl::X); friend class $(Y|legacy::impl::Y);",
            pol,
        );
        let _ = zzc_report(&format!("zz232c_ft_udir_{t}"), &r, "m.cpp", "use()");
    }
}

/// a2 through the harness: a QUALIFIED template-id friend (R3 respelled, so no
/// `requalified_friend_spelling` rejection hides it) and a more constrained `acme::g`
/// in a dependency.
#[test]
fn zz232c_friend_spec_qualified_arrival() {
    let dep = "#pragma once\nnamespace acme { template <class U> requires true constexpr int g(U u) { if constexpr (requires { u.p; }) return 5; else return 2; } }\n";
    let x = "#pragma once\n#include \"dep/acme.h\"\n\
             namespace legacy {\n\
             template <class U> constexpr int g(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }\n\
             struct C { friend constexpr int $(::legacy::g|legacy::g)<>(C); private: int p = 1; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::g)<$(legacy::C)>($(legacy::C){}); }\n";
    let r = run("zz232c_fq_arrival", &[("dep/acme.h", dep), ("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
    let _ = zzc_report("zz232c_fq_arrival", &r, "m.cpp", "use()");
}

/// The unqualified template-id friend with the same constrained arrival (a2 itself).
#[test]
fn zz232c_friend_spec_unqualified_arrival() {
    let dep = "#pragma once\nnamespace acme { template <class U> requires true constexpr int g(U u) { if constexpr (requires { u.p; }) return 5; else return 2; } }\n";
    let x = "#pragma once\n#include \"dep/acme.h\"\n\
             namespace legacy {\n\
             template <class U> constexpr int g(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }\n\
             struct C { friend constexpr int $(g|legacy::g)<>(C); private: int p = 1; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::g)<$(legacy::C)>($(legacy::C){}); }\n";
    let r = run("zz232c_fu_arrival", &[("dep/acme.h", dep), ("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
    let _ = zzc_report("zz232c_fu_arrival", &r, "m.cpp", "use()");
}
