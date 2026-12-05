//! The review of P-b (224r), landed as permanent tests in its fix round: end-to-end
//! probes (plan, reference render, verify) of the bug class "a policy or declare target bound by matching printed names instead of
//! by the structured designator or unit id". Each probe converges, renders, and (in
//! `slip_cli`'s `relocate_render_verify`) runs verify; then a checker program, compiled
//! with clang 19 against the pre and the post image, evaluates the stayed name: the
//! exit codes must agree (the name still designates what it did).

use super::*;

const DEP: &str = "#pragma once\nnamespace dep { inline int g(double) { return 1; }\n\
    inline int f(double) { return 1; }\n\
    template <class T> struct TT { int v = 3; };\n\
    enum class E { Red = 5 }; }\n";

/// Compiles `#define main zz_main_` + `#include "<inc>"` + `int main() { return <expr>; }`
/// against `zz_pre` and `zz_post`, runs both and returns the exit codes (`None`: the
/// image does not compile, with the diagnostic).
fn checker(done: &Done, inc: &str, expr: &str) -> [Result<i32, String>; 2] {
    let cc = compiler();
    let root = done.fx.tree.root();
    ["zz_pre", "zz_post"].map(|img| {
        let dir = root.join(img);
        let src = dir.join("zz_checker.cpp");
        std::fs::write(
            &src,
            format!(
                "#define main zz_main_\n#include \"{inc}\"\n#undef main\nint main() {{ return {expr}; }}\n"
            ),
        )
        .unwrap();
        let exe = dir.join("zz_checker.out");
        let o = std::process::Command::new(&cc)
            .args(["-std=c++20", "-Wno-everything"])
            .arg(format!("-I{}", dir.display()))
            .arg(&src)
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        if !o.status.success() {
            return Err(String::from_utf8_lossy(&o.stderr).lines().take(3).collect::<Vec<_>>().join(" / "));
        }
        Ok(std::process::Command::new(&exe).status().unwrap().code().unwrap_or(-1))
    })
}

fn post_text(done: &Done, rel: &str) -> String {
    std::fs::read_to_string(done.fx.tree.root().join("zz_post").join(rel)).unwrap_or_default()
}

fn same(tag: &str, done: &Done, inc: &str, expr: &str) {
    let [pre, post] = checker(done, inc, expr);
    let mut posts = String::new();
    for (rel, _, _) in &done.fx.sources {
        let _ = write!(posts, "--- {rel}\n{}", post_text(done, rel));
    }
    eprintln!("pb-review {tag}: `{expr}`: pre {pre:?} post {post:?}\n{posts}");
    assert_eq!(pre, post, "{tag}: `{expr}` differs:\n{posts}\n{}", done.summary());
}

/// Q1(a): an overload set, part from a using-declaration, part own.
#[test]
fn pb_review_e2e_overload_mix() {
    let x = "#pragma once\n#include \"dep/d.h\"\n\
             namespace legacy { using dep::g; inline int g(int) { return 10; } inline int m() { return 2; } }\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::g|legacy::g(int))(1) == 10 \
             && $(legacy::m)() == 2 ? 0 : 1; }\n";
    for (pn, pol) in [("stay_g", "stay legacy::g\n"), ("stay_g_int", "stay legacy::g(int)\n")] {
        let tag = format!("pb_rev_e2e_mix_{pn}");
        let r = run(&tag, &[("dep/d.h", DEP), ("x.h", x), ("m.cpp", m)], &one("m.cpp"), pol);
        link_run(&tag, &r, &["m.cpp"]);
        if pn == "stay_g" {
            same(&tag, &r, "x.h", "legacy::g(1.5) * 100 + legacy::g(1)");
        } else {
            same(&tag, &r, "x.h", "legacy::g(1)");
            eprintln!("pb-review {tag}: (not required) {:?}", checker(&r, "x.h", "legacy::g(1.5)"));
        }
    }
}

/// Q1(b): a using-declaration inside an inline namespace.
#[test]
fn pb_review_e2e_inline_ns() {
    let x = "#pragma once\n#include \"dep/d.h\"\n\
             namespace legacy { inline namespace v1 { using dep::g; } inline int m() { return 2; } }\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::m)() == 2 ? 0 : 1; }\n";
    for (pn, pol) in [("stay_g", "stay legacy::g\n"), ("stay_v1_g", "stay legacy::v1::g\n")] {
        let tag = format!("pb_rev_e2e_inl_{pn}");
        let r = run(&tag, &[("dep/d.h", DEP), ("x.h", x), ("m.cpp", m)], &one("m.cpp"), pol);
        link_run(&tag, &r, &["m.cpp"]);
        same(&tag, &r, "x.h", "legacy::g(1.5) + 10 * legacy::v1::g(2.5)");
    }
}

/// Q1(c): re-exported through a second namespace.
#[test]
fn pb_review_e2e_reexport() {
    let x = "#pragma once\n#include \"dep/d.h\"\n\
             namespace legacy { namespace a { using dep::g; inline int ma() { return 2; } }\n\
             namespace b { using $(a::g|legacy::a::g); inline int mb() { return 3; } } }\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::a::ma)() + $(legacy::b::mb)() == 5 ? 0 : 1; }\n";
    for (pn, pol, expr) in [
        ("stay_b", "stay legacy::b::g\n", "legacy::b::g(1.5)"),
        ("stay_a", "stay legacy::a::g\n", "legacy::a::g(1.5)"),
    ] {
        let tag = format!("pb_rev_e2e_reexp_{pn}");
        let r = run(&tag, &[("dep/d.h", DEP), ("x.h", x), ("m.cpp", m)], &one("m.cpp"), pol);
        link_run(&tag, &r, &["m.cpp"]);
        same(&tag, &r, "x.h", expr);
    }
}

/// Q1(d): the nearest well-formed shape of "`using typename` at namespace scope reached
/// through a template" (namespace-scope `using typename X<int>::type;` is ill-formed,
/// clang 19: "using declaration cannot refer to class member"): a using-declaration of
/// a class template.
#[test]
fn pb_review_e2e_class_template() {
    let x = "#pragma once\n#include \"dep/d.h\"\n\
             namespace legacy { using dep::TT; inline int m() { return 2; } }\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::m)() == 2 ? 0 : 1; }\n";
    let tag = "pb_rev_e2e_tt";
    let r =
        run(tag, &[("dep/d.h", DEP), ("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::TT\n");
    link_run(tag, &r, &["m.cpp"]);
    same(tag, &r, "x.h", "legacy::TT<int>{}.v");
}

/// Q1(e): a using-declaration whose nested-name-specifier is a namespace alias.
#[test]
fn pb_review_e2e_alias() {
    let x = "#pragma once\n#include \"dep/d.h\"\n\
             namespace legacy { namespace al = ::dep; using $(al|legacy::al)::g; inline int m() { return 2; } }\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::m)() == 2 ? 0 : 1; }\n";
    let tag = "pb_rev_e2e_alias";
    let r =
        run(tag, &[("dep/d.h", DEP), ("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::g\n");
    link_run(tag, &r, &["m.cpp"]);
    same(tag, &r, "x.h", "legacy::g(1.5)");
}

/// Q1(f): the same using-declaration in two TUs.
#[test]
fn pb_review_e2e_two_tus() {
    let a = "#include \"dep/d.h\"\nnamespace legacy { using dep::g; inline int ma() { return 2; } }\n\
             int fb();\nint main() { return $(legacy::ma)() + fb() == 5 ? 0 : 1; }\n";
    let b = "#include \"dep/d.h\"\nnamespace legacy { using dep::g; inline int mb() { return 3; } }\n\
             int fb() { return $(legacy::mb)(); }\n";
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[]), ("b.cpp", &[])];
    let tag = "pb_rev_e2e_two_tus";
    let r = run(tag, &[("dep/d.h", DEP), ("a.cpp", a), ("b.cpp", b)], &obs, "stay legacy::g\n");
    link_run(tag, &r, &["a.cpp", "b.cpp"]);
    // Checked with b.cpp's TU (it defines `fb`, which a.cpp's code calls).
    same(tag, &r, "b.cpp", "legacy::g(1.5) + fb()");
    // a.cpp's own using-declaration: the post text keeps it in `legacy`.
    let squeezed: String = post_text(&r, "a.cpp").split_whitespace().collect();
    assert!(squeezed.contains("namespacelegacy{usingdep::g;"), "{}", post_text(&r, "a.cpp"));
}

/// Q1(g): a hidden friend and a block-scope extern of the same name.
#[test]
fn pb_review_e2e_friend_and_block() {
    let m = "namespace legacy { struct S { friend int f(S) { return 4; } };\n\
             inline int h() { extern int f(double); return f(1.5); } inline int m() { return 2; } }\n\
             namespace legacy { int f(double) { return 5; } }\n\
             int main() { return f(legacy::S{}) + $(legacy::h)() + $(legacy::m)() == 11 ? 0 : 1; }\n";
    let tag = "pb_rev_e2e_friend_block";
    let r = run(tag, &[("m.cpp", m)], &one("m.cpp"), "stay legacy::f\n");
    link_run(tag, &r, &["m.cpp"]);
    same(tag, &r, "m.cpp", "f(legacy::S{}) * 10 + legacy::f(1.5)");
}

/// A C++20 using-declarator naming an enumerator (`using dep::E::Red;`, not `using
/// enum`): `stay legacy::Red` binds it and keeps it.
#[test]
fn pb_review_e2e_using_enumerator() {
    let x = "#pragma once\n#include \"dep/d.h\"\n\
             namespace legacy { using dep::E::Red; inline int m() { return 2; } }\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::m)() == 2 ? 0 : 1; }\n";
    let tag = "pb_rev_e2e_using_enumerator";
    let r = run(
        tag,
        &[("dep/d.h", DEP), ("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::Red\n",
    );
    link_run(tag, &r, &["m.cpp"]);
    same(tag, &r, "x.h", "int(legacy::Red)");
}

/// Q1(h): `@` of a TU-local unit in one of two files.
#[test]
fn pb_review_e2e_tu_local_at() {
    let a = "namespace legacy { static int counter = 3; inline int ma() { return 2; } }\n\
             int fb();\nint fa() { return legacy::counter; }\n\
             int main() { return fa() + fb() + $(legacy::ma)() == 12 ? 0 : 1; }\n";
    let b = "namespace legacy { static int counter = 7; }\n\
             int fb() { return legacy::counter; }\n";
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[]), ("b.cpp", &[])];
    let files = [("a.cpp", a), ("b.cpp", b)];
    let tag = "pb_rev_e2e_tu_local_at";
    // One fixture (a TU-local unit id hashes the file's absolute path, so a second
    // fixture's tree answers to other ids): the fold's unit ids of the two `counter`s
    // (`stay legacy::counter` binds both), then `stay @<a.cpp's, 16 digits>`.
    let fx = Fixture::build(tag, &files, &obs);
    let fold_with = |policy: &str| {
        let mut opts =
            FoldOptions::new(rule(), fx.ownership.clone(), Wraps::Wired, Derived::Unwired);
        opts.policy = Policy::parse(policy).unwrap();
        fold(&fx.shards, &fx.store.blobs, &fx.files_map, &mut opts)
    };
    let locals = |out: &FoldOutput| -> Vec<(String, Digest)> {
        out.stay_set
            .local_kept
            .iter()
            .map(|l| {
                (
                    String::from_utf8_lossy(&l.file).into_owned(),
                    slip_model::migrate::local_unit_key(&l.key, &l.file),
                )
            })
            .collect()
    };
    let all = locals(&fold_with("stay legacy::counter\n").unwrap());
    eprintln!("pb-review {tag}: name binds {all:?}");
    assert_eq!(all.len(), 2, "{all:?}");
    for want in ["/a.cpp", "/b.cpp"] {
        let id = all.iter().find(|(f, _)| f.ends_with(want)).unwrap().1;
        let out = fold_with(&format!("stay @{}\n", &id.to_string()[..16]))
            .unwrap_or_else(|e| panic!("{e}"));
        let kept = locals(&out);
        eprintln!("pb-review {tag}: `@` of {want} keeps {kept:?}");
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert!(kept[0].0.ends_with(want), "{kept:?}");
    }
    // The raw KeyId (16 digits) of the TU-local units names no unit.
    let out = fold_with("stay legacy::counter\n").unwrap();
    let raw = out.stay_set.local_kept[0].key;
    let r = fold_with(&format!("stay @{}\n", &raw.to_string()[..16]));
    eprintln!(
        "pb-review {tag}: raw KeyId @: {:?}",
        r.as_ref().map(&locals).map_err(ToString::to_string)
    );
    assert!(r.is_err() || locals(r.as_ref().unwrap()).is_empty());
}

/// Review of P-b, F1 variant (bug class: a target bound by something other than the one
/// structured unit-id source): `sp` is declared in a.cpp BEFORE the header that
/// redeclares it, so a.cpp's unit id is a.cpp's and b.cpp's is the header's: two ids
/// that share the header's declaration text. `stay @<either one>` must never split that
/// text: the render refuses the split (`IncludeSplit`), the refusal's pin keeps the
/// other unit too, and the images compile, verify, link and run to the same values.
/// (The references to `sp` are written `legacy::sp` and left alone by the reference
/// render: an image that moved either `sp` would not compile.)
#[test]
fn pb_review_e2e_tu_local_ids_share_header_text() {
    let h = "#pragma once\nnamespace legacy { static int sp(); inline int m() { return 2; } }\n";
    let a = "namespace legacy { static int sp(); }\n#include \"h.h\"\n\
             namespace legacy { static int sp() { return 3; } }\n\
             int fb();\nint main() { return legacy::sp() + fb() + $(legacy::m)() == 12 ? 0 : 1; }\n";
    let b = "#include \"h.h\"\nnamespace legacy { static int sp() { return 7; } }\n\
             int fb() { return legacy::sp(); }\n";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[]), ("b.cpp", &[])];
    let locals = |out: &FoldOutput| -> Vec<(String, Digest)> {
        out.stay_set
            .local_kept
            .iter()
            .map(|l| {
                let f = String::from_utf8_lossy(&l.file).into_owned();
                (f, slip_model::migrate::local_unit_key(&l.key, &l.file))
            })
            .collect()
    };
    for keep in ["/a.cpp", "/h.h"] {
        let tag = format!("pb_rev_e2e_sp_keep_{}", keep.trim_start_matches('/').replace('.', "_"));
        let fx = Fixture::build(&tag, &files, &obs);
        let mut opts =
            FoldOptions::new(rule(), fx.ownership.clone(), Wraps::Wired, Derived::Unwired);
        opts.policy = Policy::parse("stay legacy::sp\n").unwrap();
        let ids = locals(&fold(&fx.shards, &fx.store.blobs, &fx.files_map, &mut opts).unwrap());
        // Two unit ids: a.cpp's (its first declaration is a.cpp's) and the header's
        // (b.cpp's first declaration is the header's).
        assert_eq!(ids.len(), 2, "{ids:?}");
        assert!(ids.iter().any(|(f, _)| f.ends_with("/a.cpp")), "{ids:?}");
        assert!(ids.iter().any(|(f, _)| f.ends_with("/h.h")), "{ids:?}");
        let id = ids.iter().find(|(f, _)| f.ends_with(keep)).unwrap().1;
        let policy = format!("stay @{}\n", &id.to_string()[..16]);
        let done = converge_fx(&tag, fx, &policy);
        let kept = locals(&done.out);
        eprintln!("pb-review {tag}: kept {kept:?}\n{}", done.summary());
        // The first round refused the split; the converged plan keeps both units.
        assert!(done.rounds.len() >= 2 && !done.rounds[0].is_empty(), "{tag}: {:?}", done.rounds);
        assert_eq!(kept, ids, "{tag}: both `sp` units stay");
        // Verify reads the pre image, another tree: its `stay @<id>` is the same unit's id
        // there (a TU-local id hashes the file's absolute path, `spec/model.md` §3.1).
        let root = done.fx.tree.root().to_path_buf();
        let pre = root.join("zz_pre");
        std::fs::create_dir_all(&pre).unwrap();
        let pre = std::fs::canonicalize(&pre).unwrap();
        let l = done
            .out
            .stay_set
            .local_kept
            .iter()
            .find(|l| l.file.ends_with(keep.as_bytes()))
            .unwrap();
        let rel = l.file.strip_prefix(format!("{}/", root.to_string_lossy()).as_bytes()).unwrap();
        let file = [format!("{}/", pre.to_string_lossy()).as_bytes(), rel].concat();
        let pre_policy = format!("stay @{}\n", slip_model::migrate::local_unit_key(&l.key, &file));
        check_images(&tag, &done, &obs, &pre_policy);
        link_run(&tag, &done, &["a.cpp", "b.cpp"]);
    }
}

// Re-check b of P-b fix round 1 (the reviewer's Q2 probes, landed as permanent tests):
// the dangerous direction of the "first declaration in its TU" unit-id rule. Bug class:
// a target bound by something other than the one structured unit-id source. Each image
// is compiled, linked and run with clang 19; every one verifies except the stated
// known limit (`pb_recheck_b_e2e_macro_tu_local_from_header_macro`, a legitimate split
// verify rejects, `spec/verify.md` §2.3).

/// The fold's TU-local stayers as `(file, unit id)`, sorted, deduplicated.
fn rb_locals(out: &FoldOutput) -> Vec<(String, Digest)> {
    let mut v: Vec<(String, Digest)> = out
        .stay_set
        .local_kept
        .iter()
        .map(|l| {
            (
                String::from_utf8_lossy(&l.file).into_owned(),
                slip_model::migrate::local_unit_key(&l.key, &l.file),
            )
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

fn rb_fold(fx: &Fixture, policy: &str) -> Result<FoldOutput, String> {
    let mut opts = FoldOptions::new(rule(), fx.ownership.clone(), Wraps::Wired, Derived::Unwired);
    opts.policy = Policy::parse(policy).unwrap();
    fold(&fx.shards, &fx.store.blobs, &fx.files_map, &mut opts).map_err(|e| e.to_string())
}

/// The pre-image policy `stay @<id>` for the fold's local stayer in a file ending `keep`
/// (a TU-local id hashes the absolute path: verify reads `zz_pre`).
fn rb_pre_policy(done: &Done, keep: &str) -> String {
    let root = done.fx.tree.root().to_path_buf();
    let pre = root.join("zz_pre");
    std::fs::create_dir_all(&pre).unwrap();
    let pre = std::fs::canonicalize(&pre).unwrap();
    let l =
        done.out.stay_set.local_kept.iter().find(|l| l.file.ends_with(keep.as_bytes())).unwrap();
    let rel = l.file.strip_prefix(format!("{}/", root.to_string_lossy()).as_bytes()).unwrap();
    let file = [format!("{}/", pre.to_string_lossy()).as_bytes(), rel].concat();
    format!("stay @{}\n", slip_model::migrate::local_unit_key(&l.key, &file))
}

/// Writes and compiles the pre and post images, no verify (a split verify cannot
/// accept, `spec/verify.md` §2.3 known limit).
fn rb_images(tag: &str, done: &Done, obs: &[(&str, &[&str])]) {
    let root = done.fx.tree.root();
    let (pre_dir, post_dir) = (root.join("zz_pre"), root.join("zz_post"));
    let mut posts = Vec::new();
    for (rel, pre, marks) in &done.fx.sources {
        let post = render(done, rel, pre, marks);
        for (d, text) in [(&pre_dir, pre.as_str()), (&post_dir, post.as_str())] {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
            std::fs::write(d.join(rel), text).unwrap();
        }
        posts.push(format!("--- {rel}\n{post}"));
    }
    eprintln!("pb-recheck-b {tag}: post\n{}\n{}", posts.join("\n"), done.summary());
    let cc = compiler();
    for &(main, args) in obs {
        let (ok, diag) = clang(&cc, &pre_dir, main, args);
        assert!(ok, "{tag}: pre {main}:\n{diag}");
        let (ok, diag) = clang(&cc, &post_dir, main, args);
        assert!(ok, "{tag}: post {main}:\n{diag}\n{}", posts.join("\n"));
    }
}

/// Q2(a): a header-declared `static` used by an inline function of the same header.
/// One unit id (the header's) for the two TUs' `hs`; `stay @<it>` = `stay legacy::hs`.
#[test]
fn pb_recheck_b_e2e_hdr_static_used_by_inline() {
    let hdr = |q: &str| {
        format!(
            "#pragma once\nnamespace legacy {{ static int hs() {{ return 4; }}\n\
             inline int user() {{ return $(hs|={q}::hs)(); }} inline int m() {{ return 2; }} }}\n"
        )
    };
    let (h, h_moved) = (hdr("::legacy"), hdr("::acme"));
    let h = h.as_str();
    let a = "#include \"h.h\"\nint fb();\n\
             int main() { return $(legacy::user)() + fb() + $(legacy::m)() == 10 ? 0 : 1; }\n";
    let b = "#include \"h.h\"\nint fb() { return $(legacy::user)(); }\n";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[]), ("b.cpp", &[])];
    let tag = "pb_rb_hs_name";
    let r = run(tag, &files, &obs, "stay legacy::hs\n");
    link_run(tag, &r, &["a.cpp", "b.cpp"]);
    same(tag, &r, "h.h", "legacy::hs() * 10 + 1");
    let ids = rb_locals(&r.out);
    eprintln!("pb-recheck-b {tag}: {ids:?}");
    assert_eq!(ids.len(), 1, "one id: {ids:?}");
    assert!(ids[0].0.ends_with("/h.h"), "{ids:?}");
    // `stay @<the id>` over one fixture: the same stayers.
    let tag = "pb_rb_hs_at";
    let fx = Fixture::build(tag, &files, &obs);
    let ids = rb_locals(&rb_fold(&fx, "stay legacy::hs\n").unwrap());
    let pol = format!("stay @{}\n", &ids[0].1.to_string()[..16]);
    let done = converge_fx(tag, fx, &pol);
    assert_eq!(rb_locals(&done.out), ids, "{}", done.summary());
    let pre_pol = rb_pre_policy(&done, "/h.h");
    check_images(tag, &done, &obs, &pre_pol);
    link_run(tag, &done, &["a.cpp", "b.cpp"]);
    same(tag, &done, "h.h", "legacy::hs() * 10 + 1");
    // `stay legacy::user`: `hs` moves, the user stays and calls it qualified.
    let tag = "pb_rb_hs_user";
    let files = [("h.h", h_moved.as_str()), ("a.cpp", a), ("b.cpp", b)];
    let r = run(tag, &files, &obs, "stay legacy::user\n");
    link_run(tag, &r, &["a.cpp", "b.cpp"]);
    same(tag, &r, "h.h", "legacy::user()");
}

/// Q2(b): an unnamed-namespace class declared in the header and defined (differently)
/// in two `.cpp` files: two entities, one unit id (the header's). `@` keeps both.
#[test]
fn pb_recheck_b_e2e_anon_class_hdr_two_defs() {
    let h =
        "#pragma once\nnamespace legacy { namespace { struct C; } inline int m() { return 2; } }\n";
    let a = "#include \"h.h\"\nnamespace legacy { namespace { struct C { int v = 3; }; } }\n\
             int fb();\nint main() { return legacy::C{}.v + fb() + $(legacy::m)() == 12 ? 0 : 1; }\n";
    let b = "#include \"h.h\"\nnamespace legacy { namespace { struct C { int v = 7; }; } }\n\
             int fb() { return legacy::C{}.v; }\n";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[]), ("b.cpp", &[])];
    let tag = "pb_rb_anon_c";
    let fx = Fixture::build(tag, &files, &obs);
    let out = rb_fold(&fx, "stay legacy::(anonymous namespace)::C\n").unwrap();
    let ids = rb_locals(&out);
    eprintln!("pb-recheck-b {tag}: {ids:?}");
    assert_eq!(ids.len(), 1, "{ids:?}");
    assert!(ids[0].0.ends_with("/h.h"), "{ids:?}");
    let pol = format!("stay @{}\n", &ids[0].1.to_string()[..16]);
    let done = converge_fx(tag, fx, &pol);
    assert_eq!(rb_locals(&done.out), ids, "{}", done.summary());
    let pre_pol = rb_pre_policy(&done, "/h.h");
    check_images(tag, &done, &obs, &pre_pol);
    link_run(tag, &done, &["a.cpp", "b.cpp"]);
}

/// Q2(b'): as (b), a.cpp declaring `C` before the header: two ids sharing the header's
/// `struct C;`. `stay @<a.cpp's>` must not split the header text.
#[test]
fn pb_recheck_b_e2e_anon_class_cpp_first() {
    let h =
        "#pragma once\nnamespace legacy { namespace { struct C; } inline int m() { return 2; } }\n";
    let a = "namespace legacy { namespace { struct C; } }\n#include \"h.h\"\n\
             namespace legacy { namespace { struct C { int v = 3; }; } }\n\
             int fb();\nint main() { return legacy::C{}.v + fb() + $(legacy::m)() == 12 ? 0 : 1; }\n";
    let b = "#include \"h.h\"\nnamespace legacy { namespace { struct C { int v = 7; }; } }\n\
             int fb() { return legacy::C{}.v; }\n";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[]), ("b.cpp", &[])];
    for keep in ["/a.cpp", "/h.h"] {
        let tag = format!("pb_rb_anon_c_first_{}", keep.trim_start_matches('/').replace('.', "_"));
        let fx = Fixture::build(&tag, &files, &obs);
        let ids = rb_locals(&rb_fold(&fx, "stay legacy::(anonymous namespace)::C\n").unwrap());
        eprintln!("pb-recheck-b {tag}: {ids:?}");
        assert_eq!(ids.len(), 2, "{ids:?}");
        let id = ids.iter().find(|(f, _)| f.ends_with(keep)).unwrap().1;
        let done = converge_fx(&tag, fx, &format!("stay @{}\n", &id.to_string()[..16]));
        eprintln!("pb-recheck-b {tag}: kept {:?}\n{}", rb_locals(&done.out), done.summary());
        assert_eq!(rb_locals(&done.out), ids, "{tag}: both C stay");
        let pre_pol = rb_pre_policy(&done, keep);
        check_images(&tag, &done, &obs, &pre_pol);
        link_run(&tag, &done, &["a.cpp", "b.cpp"]);
    }
}

/// Q2(c): a TU-local unit a macro defined in a header writes, invoked in each `.cpp`:
/// a unit id per expansion file. `stay @<a.cpp's>` keeps a.cpp's only (no shared text):
/// a legitimate split, compiled and run (verify's known limit rejects it).
#[test]
fn pb_recheck_b_e2e_macro_tu_local_from_header_macro() {
    let hm = "#pragma once\n#define MKS(n, v) static int n() { return v; }\n";
    let a = "#include \"hm.h\"\nnamespace legacy { MKS(mk, 3) inline int ma() { return 2; } }\n\
             int fb();\nint main() { return $(legacy::mk|=legacy::mk)() + fb() + $(legacy::ma)() == 12 ? 0 : 1; }\n";
    let b = "#include \"hm.h\"\nnamespace legacy { MKS(mk, 7) }\nint fb() { return $(legacy::mk|=acme::mk)(); }\n";
    let files = [("hm.h", hm), ("a.cpp", a), ("b.cpp", b)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[]), ("b.cpp", &[])];
    let tag = "pb_rb_mks";
    let fx = Fixture::build(tag, &files, &obs);
    let ids = rb_locals(&rb_fold(&fx, "stay legacy::mk\n").unwrap());
    eprintln!("pb-recheck-b {tag}: {ids:?}");
    assert_eq!(ids.len(), 2, "{ids:?}");
    assert!(
        ids.iter().any(|(f, _)| f.ends_with("/a.cpp"))
            && ids.iter().any(|(f, _)| f.ends_with("/b.cpp"))
    );
    let id = ids.iter().find(|(f, _)| f.ends_with("/a.cpp")).unwrap().1;
    let done = converge_fx(tag, fx, &format!("stay @{}\n", &id.to_string()[..16]));
    let kept = rb_locals(&done.out);
    eprintln!("pb-recheck-b {tag}: kept {kept:?}\n{}", done.summary());
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(kept[0].0.ends_with("/a.cpp"), "{kept:?}");
    rb_images(tag, &done, &obs);
    link_run(tag, &done, &["a.cpp", "b.cpp"]);
}

/// Q2(c'): the macro invoked inside a header both TUs include: one id (the header's,
/// the expansion file); `@` keeps both TUs' units.
#[test]
fn pb_recheck_b_e2e_macro_tu_local_invoked_in_header() {
    let hm = "#pragma once\n#define MKS(n, v) static int n() { return v; }\n";
    let h = "#pragma once\n#include \"hm.h\"\nnamespace legacy { MKS(hk, 5) inline int m() { return 2; } }\n";
    let a = "#include \"h.h\"\nint fb();\nint main() { return legacy::hk() + fb() + $(legacy::m)() == 12 ? 0 : 1; }\n";
    let b = "#include \"h.h\"\nint fb() { return legacy::hk(); }\n";
    let files = [("hm.h", hm), ("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[]), ("b.cpp", &[])];
    let tag = "pb_rb_mks_hdr";
    let fx = Fixture::build(tag, &files, &obs);
    let ids = rb_locals(&rb_fold(&fx, "stay legacy::hk\n").unwrap());
    eprintln!("pb-recheck-b {tag}: {ids:?}");
    assert_eq!(ids.len(), 1, "{ids:?}");
    assert!(ids[0].0.ends_with("/h.h"), "{ids:?}");
    let done = converge_fx(tag, fx, &format!("stay @{}\n", &ids[0].1.to_string()[..16]));
    assert_eq!(rb_locals(&done.out), ids, "{}", done.summary());
    let pre_pol = rb_pre_policy(&done, "/h.h");
    check_images(tag, &done, &obs, &pre_pol);
    link_run(tag, &done, &["a.cpp", "b.cpp"]);
}

/// Q2 (mine): a `static` function template declared in the header and defined in both
/// `.cpp` files: is "first declaration" the header's for a template too (one id)?
#[test]
fn pb_recheck_b_e2e_static_template_hdr() {
    let h = "#pragma once\nnamespace legacy { template <class T> static int ft(T); inline int m() { return 2; } }\n";
    let a = "#include \"h.h\"\nnamespace legacy { template <class T> static int ft(T) { return 3; } }\n\
             int fb();\nint main() { return legacy::ft(1) + fb() + $(legacy::m)() == 12 ? 0 : 1; }\n";
    let b = "#include \"h.h\"\nnamespace legacy { template <class T> static int ft(T) { return 7; } }\n\
             int fb() { return legacy::ft(1); }\n";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[]), ("b.cpp", &[])];
    let tag = "pb_rb_ft";
    let fx = Fixture::build(tag, &files, &obs);
    let ids = rb_locals(&rb_fold(&fx, "stay legacy::ft\n").unwrap());
    eprintln!("pb-recheck-b {tag}: {ids:?}");
    assert!(!ids.is_empty(), "{ids:?}");
    let id = ids[0].1;
    let done = converge_fx(tag, fx, &format!("stay @{}\n", &id.to_string()[..16]));
    eprintln!("pb-recheck-b {tag}: kept {:?}\n{}", rb_locals(&done.out), done.summary());
    assert_eq!(rb_locals(&done.out), ids, "every ft stays");
    assert_eq!(ids.len(), 1, "one id, the header's: {ids:?}");
    assert!(ids[0].0.ends_with("/h.h"), "{ids:?}");
    let pre_pol = rb_pre_policy(&done, "/h.h");
    check_images(tag, &done, &obs, &pre_pol);
    link_run(tag, &done, &["a.cpp", "b.cpp"]);
}

/// Re-check b of P-b, SF-1 (mutant Y2, "`relocate::is_internal_linkage` by linkage only"):
/// the ownership extract lists every TU-local namespace-scope unit under `--from` in
/// its file's `local` entries (W3), by the one TU-local predicate (`spec/model.md`
/// §3.1), with its file from the one function. A using-declaration in an unnamed
/// namespace has no linkage of its own: in a dependency's header (not owned, so no
/// "plain unit" either) only the TU-local test lists it, as a dependency entry under
/// that header.
#[test]
fn pb_recheck_b_dependency_unnamed_using_decl_is_local() {
    let dep = "#pragma once\nnamespace dep2 { inline int ud() { return 4; } }\n\
               namespace legacy { namespace { using dep2::ud; } }\n";
    let a = "#include \"d.h\"\nnamespace legacy { inline int m() { return 2; } }\n\
             int main() { return legacy::ud() + $(legacy::m)() == 6 ? 0 : 1; }\n";
    let files = [("dep/d.h", dep), ("a.cpp", a)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
    let tag = "pb_rb_dep_unnamed_ud";
    let fx = Fixture::build(tag, &files, &obs);
    let mut locals = Vec::new();
    for o in &fx.extracted {
        for (blob, _) in o.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
                for ent in OwnershipFact::from_bytes(pl).unwrap().local {
                    locals.push((String::from_utf8_lossy(&blob.file).into_owned(), ent));
                }
            }
        }
    }
    let ud: Vec<_> = locals.iter().filter(|(_, e)| e.name.ends_with("::ud")).collect();
    eprintln!("pb-recheck-b {tag}: {ud:?}");
    assert_eq!(ud.len(), 1, "{locals:?}");
    assert!(ud[0].0.ends_with("/dep/d.h"), "{ud:?}");
    assert!(ud[0].1.dependency, "{ud:?}");
    let r = run(tag, &files, &obs, "");
    link_run(tag, &r, &["a.cpp"]);
}
