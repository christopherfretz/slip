//! Re-check b of P-b fix round 1 (zz probes, not for landing as is): Q2, the dangerous
//! direction of the "first declaration in its TU" unit-id rule. Bug class: a target
//! bound by something other than the one structured unit-id source.

use super::*;

/// Compiles `#define main zz_main_` + `#include "<inc>"` + `int main() { return <expr>; }`
/// against `zz_pre` and `zz_post`, runs both and returns the exit codes (`None`: the
/// image does not compile, with the diagnostic).
fn checker(done: &Done, inc: &str, expr: &str) -> [Result<i32, String>; 2] {
    let cc = compiler().expect("clang++-19");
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


/// The fold's TU-local stayers as `(file, unit id)`, sorted, deduplicated.
fn zz_locals(out: &FoldOutput) -> Vec<(String, Digest)> {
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

fn zz_fold(fx: &Fixture, policy: &str) -> Result<FoldOutput, String> {
    let mut opts = FoldOptions::new(rule(), fx.ownership.clone());
    opts.policy = Policy::parse(policy).unwrap();
    fold(&fx.shards, &fx.store.blobs, &fx.files_map, &mut opts).map_err(|e| e.to_string())
}

/// The pre-image policy `stay @<id>` for the fold's local stayer in a file ending `keep`
/// (a TU-local id hashes the absolute path: verify reads `zz_pre`).
fn zz_pre_policy(done: &Done, keep: &str) -> String {
    let root = done.fx.tree.root().to_path_buf();
    let pre = root.join("zz_pre");
    std::fs::create_dir_all(&pre).unwrap();
    let pre = std::fs::canonicalize(&pre).unwrap();
    let l = done.out.stay_set.local_kept.iter().find(|l| l.file.ends_with(keep.as_bytes())).unwrap();
    let rel = l.file.strip_prefix(format!("{}/", root.to_string_lossy()).as_bytes()).unwrap();
    let file = [format!("{}/", pre.to_string_lossy()).as_bytes(), rel].concat();
    format!("stay @{}\n", slip_model::migrate::local_unit_key(&l.key, &file))
}

/// Writes and compiles the pre and post images, no verify (a split verify cannot
/// accept, `spec/verify.md` §2.3 known limit).
fn zz_images(tag: &str, done: &Done, obs: &[(&str, &[&str])]) {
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
    eprintln!("zz {tag}: post\n{}\n{}", posts.join("\n"), done.summary());
    if let Some(cc) = compiler() {
        for &(main, args) in obs {
            let (ok, diag) = clang(&cc, &pre_dir, main, args);
            assert!(ok, "{tag}: pre {main}:\n{diag}");
            let (ok, diag) = clang(&cc, &post_dir, main, args);
            assert!(ok, "{tag}: post {main}:\n{diag}\n{}", posts.join("\n"));
        }
    }
}

/// Q2(a): a header-declared `static` used by an inline function of the same header.
/// One unit id (the header's) for the two TUs' `hs`; `stay @<it>` = `stay legacy::hs`.
#[test]
fn zz_review224pbb_hdr_static_used_by_inline() {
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
    let tag = "zz_rb_hs_name";
    let r = run(tag, &files, &obs, "stay legacy::hs\n");
    link_run(tag, &r, &["a.cpp", "b.cpp"]);
    same(tag, &r, "h.h", "legacy::hs() * 10 + 1");
    let ids = zz_locals(&r.out);
    eprintln!("zz {tag}: {ids:?}");
    assert_eq!(ids.len(), 1, "one id: {ids:?}");
    assert!(ids[0].0.ends_with("/h.h"), "{ids:?}");
    // `stay @<the id>` over one fixture: the same stayers.
    let tag = "zz_rb_hs_at";
    let fx = Fixture::build(tag, &files, &obs);
    let ids = zz_locals(&zz_fold(&fx, "stay legacy::hs\n").unwrap());
    let pol = format!("stay @{}\n", &ids[0].1.to_string()[..16]);
    let done = converge_fx(tag, fx, &pol);
    assert_eq!(zz_locals(&done.out), ids, "{}", done.summary());
    let pre_pol = zz_pre_policy(&done, "/h.h");
    check_images(tag, &done, &obs, &pre_pol);
    link_run(tag, &done, &["a.cpp", "b.cpp"]);
    same(tag, &done, "h.h", "legacy::hs() * 10 + 1");
    // `stay legacy::user`: `hs` moves, the user stays and calls it qualified.
    let tag = "zz_rb_hs_user";
    let files = [("h.h", h_moved.as_str()), ("a.cpp", a), ("b.cpp", b)];
    let r = run(tag, &files, &obs, "stay legacy::user\n");
    link_run(tag, &r, &["a.cpp", "b.cpp"]);
    same(tag, &r, "h.h", "legacy::user()");
}

/// Q2(b): an unnamed-namespace class declared in the header and defined (differently)
/// in two `.cpp` files: two entities, one unit id (the header's). `@` keeps both.
#[test]
fn zz_review224pbb_anon_class_hdr_two_defs() {
    let h = "#pragma once\nnamespace legacy { namespace { struct C; } inline int m() { return 2; } }\n";
    let a = "#include \"h.h\"\nnamespace legacy { namespace { struct C { int v = 3; }; } }\n\
             int fb();\nint main() { return legacy::C{}.v + fb() + $(legacy::m)() == 12 ? 0 : 1; }\n";
    let b = "#include \"h.h\"\nnamespace legacy { namespace { struct C { int v = 7; }; } }\n\
             int fb() { return legacy::C{}.v; }\n";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[]), ("b.cpp", &[])];
    let tag = "zz_rb_anon_c";
    let fx = Fixture::build(tag, &files, &obs);
    let out = zz_fold(&fx, "stay legacy::(anonymous namespace)::C\n").unwrap();
    let ids = zz_locals(&out);
    eprintln!("zz {tag}: {ids:?}");
    assert_eq!(ids.len(), 1, "{ids:?}");
    assert!(ids[0].0.ends_with("/h.h"), "{ids:?}");
    let pol = format!("stay @{}\n", &ids[0].1.to_string()[..16]);
    let done = converge_fx(tag, fx, &pol);
    assert_eq!(zz_locals(&done.out), ids, "{}", done.summary());
    let pre_pol = zz_pre_policy(&done, "/h.h");
    check_images(tag, &done, &obs, &pre_pol);
    link_run(tag, &done, &["a.cpp", "b.cpp"]);
}

/// Q2(b'): as (b), a.cpp declaring `C` before the header: two ids sharing the header's
/// `struct C;`. `stay @<a.cpp's>` must not split the header text.
#[test]
fn zz_review224pbb_anon_class_cpp_first() {
    let h = "#pragma once\nnamespace legacy { namespace { struct C; } inline int m() { return 2; } }\n";
    let a = "namespace legacy { namespace { struct C; } }\n#include \"h.h\"\n\
             namespace legacy { namespace { struct C { int v = 3; }; } }\n\
             int fb();\nint main() { return legacy::C{}.v + fb() + $(legacy::m)() == 12 ? 0 : 1; }\n";
    let b = "#include \"h.h\"\nnamespace legacy { namespace { struct C { int v = 7; }; } }\n\
             int fb() { return legacy::C{}.v; }\n";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[]), ("b.cpp", &[])];
    for keep in ["/a.cpp", "/h.h"] {
        let tag = format!("zz_rb_anon_c_first_{}", keep.trim_start_matches('/').replace('.', "_"));
        let fx = Fixture::build(&tag, &files, &obs);
        let ids = zz_locals(&zz_fold(&fx, "stay legacy::(anonymous namespace)::C\n").unwrap());
        eprintln!("zz {tag}: {ids:?}");
        assert_eq!(ids.len(), 2, "{ids:?}");
        let id = ids.iter().find(|(f, _)| f.ends_with(keep)).unwrap().1;
        let done = converge_fx(&tag, fx, &format!("stay @{}\n", &id.to_string()[..16]));
        eprintln!("zz {tag}: kept {:?}\n{}", zz_locals(&done.out), done.summary());
        assert_eq!(zz_locals(&done.out), ids, "{tag}: both C stay");
        let pre_pol = zz_pre_policy(&done, keep);
        check_images(&tag, &done, &obs, &pre_pol);
        link_run(&tag, &done, &["a.cpp", "b.cpp"]);
    }
}

/// Q2(c): a TU-local unit a macro defined in a header writes, invoked in each `.cpp`:
/// a unit id per expansion file. `stay @<a.cpp's>` keeps a.cpp's only (no shared text):
/// a legitimate split, compiled and run (verify's known limit rejects it).
#[test]
fn zz_review224pbb_macro_tu_local_from_header_macro() {
    let hm = "#pragma once\n#define MKS(n, v) static int n() { return v; }\n";
    let a = "#include \"hm.h\"\nnamespace legacy { MKS(mk, 3) inline int ma() { return 2; } }\n\
             int fb();\nint main() { return $(legacy::mk|=legacy::mk)() + fb() + $(legacy::ma)() == 12 ? 0 : 1; }\n";
    let b = "#include \"hm.h\"\nnamespace legacy { MKS(mk, 7) }\nint fb() { return $(legacy::mk|=acme::mk)(); }\n";
    let files = [("hm.h", hm), ("a.cpp", a), ("b.cpp", b)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[]), ("b.cpp", &[])];
    let tag = "zz_rb_mks";
    let fx = Fixture::build(tag, &files, &obs);
    let ids = zz_locals(&zz_fold(&fx, "stay legacy::mk\n").unwrap());
    eprintln!("zz {tag}: {ids:?}");
    assert_eq!(ids.len(), 2, "{ids:?}");
    assert!(ids.iter().any(|(f, _)| f.ends_with("/a.cpp")) && ids.iter().any(|(f, _)| f.ends_with("/b.cpp")));
    let id = ids.iter().find(|(f, _)| f.ends_with("/a.cpp")).unwrap().1;
    let done = converge_fx(tag, fx, &format!("stay @{}\n", &id.to_string()[..16]));
    let kept = zz_locals(&done.out);
    eprintln!("zz {tag}: kept {kept:?}\n{}", done.summary());
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(kept[0].0.ends_with("/a.cpp"), "{kept:?}");
    zz_images(tag, &done, &obs);
    link_run(tag, &done, &["a.cpp", "b.cpp"]);
}

/// Q2(c'): the macro invoked inside a header both TUs include: one id (the header's,
/// the expansion file); `@` keeps both TUs' units.
#[test]
fn zz_review224pbb_macro_tu_local_invoked_in_header() {
    let hm = "#pragma once\n#define MKS(n, v) static int n() { return v; }\n";
    let h = "#pragma once\n#include \"hm.h\"\nnamespace legacy { MKS(hk, 5) inline int m() { return 2; } }\n";
    let a = "#include \"h.h\"\nint fb();\nint main() { return legacy::hk() + fb() + $(legacy::m)() == 12 ? 0 : 1; }\n";
    let b = "#include \"h.h\"\nint fb() { return legacy::hk(); }\n";
    let files = [("hm.h", hm), ("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[]), ("b.cpp", &[])];
    let tag = "zz_rb_mks_hdr";
    let fx = Fixture::build(tag, &files, &obs);
    let ids = zz_locals(&zz_fold(&fx, "stay legacy::hk\n").unwrap());
    eprintln!("zz {tag}: {ids:?}");
    assert_eq!(ids.len(), 1, "{ids:?}");
    assert!(ids[0].0.ends_with("/h.h"), "{ids:?}");
    let done = converge_fx(tag, fx, &format!("stay @{}\n", &ids[0].1.to_string()[..16]));
    assert_eq!(zz_locals(&done.out), ids, "{}", done.summary());
    let pre_pol = zz_pre_policy(&done, "/h.h");
    check_images(tag, &done, &obs, &pre_pol);
    link_run(tag, &done, &["a.cpp", "b.cpp"]);
}

/// Q2 (mine): a `static` function template declared in the header and defined in both
/// `.cpp` files: is "first declaration" the header's for a template too (one id)?
#[test]
fn zz_review224pbb_static_template_hdr() {
    let h = "#pragma once\nnamespace legacy { template <class T> static int ft(T); inline int m() { return 2; } }\n";
    let a = "#include \"h.h\"\nnamespace legacy { template <class T> static int ft(T) { return 3; } }\n\
             int fb();\nint main() { return legacy::ft(1) + fb() + $(legacy::m)() == 12 ? 0 : 1; }\n";
    let b = "#include \"h.h\"\nnamespace legacy { template <class T> static int ft(T) { return 7; } }\n\
             int fb() { return legacy::ft(1); }\n";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[]), ("b.cpp", &[])];
    let tag = "zz_rb_ft";
    let fx = Fixture::build(tag, &files, &obs);
    let ids = zz_locals(&zz_fold(&fx, "stay legacy::ft\n").unwrap());
    eprintln!("zz {tag}: {ids:?}");
    assert!(!ids.is_empty(), "{ids:?}");
    let id = ids[0].1;
    let done = converge_fx(tag, fx, &format!("stay @{}\n", &id.to_string()[..16]));
    eprintln!("zz {tag}: kept {:?}\n{}", zz_locals(&done.out), done.summary());
    assert_eq!(zz_locals(&done.out), ids, "every ft stays");
    assert_eq!(ids.len(), 1, "one id, the header's: {ids:?}");
    assert!(ids[0].0.ends_with("/h.h"), "{ids:?}");
    let pre_pol = zz_pre_policy(&done, "/h.h");
    check_images(tag, &done, &obs, &pre_pol);
    link_run(tag, &done, &["a.cpp", "b.cpp"]);
}
