//! Check d of WP-232's fallback (zz probes, not for merge).

use super::*;

/// Folds round by round (refusal pins added to the next round, as `converge` does) and
/// reports each round: `Ok(kinds)` for a round that returned, `Err(text)` for the error
/// that ended it.
fn zzd_rounds(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    policy: &str,
) -> Vec<Result<Vec<BlockRefusalKind>, String>> {
    let fx = Fixture::build_std(tag, files, obs, "c++20");
    let mut pins: Vec<Digest> = Vec::new();
    let mut out = Vec::new();
    for _ in 0..4 {
        let mut opts = FoldOptions::new(rule(), fx.ownership.clone());
        opts.policy = Policy::parse(policy).unwrap();
        opts.pins.clone_from(&pins);
        match fold(&fx.shards, &fx.store.blobs, &fx.files_map, &mut opts) {
            Err(e) => {
                out.push(Err(e.to_string()));
                break;
            }
            Ok(o) => {
                let mut kinds = Vec::new();
                let mut fresh = Vec::new();
                for p in o.file_parts.values() {
                    for b in &p.blocks {
                        for r in &b.refusals {
                            kinds.push(r.kind);
                            fresh.extend(r.pins.iter().filter(|k| !pins.contains(k)).copied());
                        }
                    }
                }
                let done = kinds.is_empty();
                out.push(Ok(kinds));
                if done || fresh.is_empty() {
                    break;
                }
                fresh.sort();
                fresh.dedup();
                pins.extend(fresh);
            }
        }
    }
    eprintln!("zzd {tag}: rounds {out:?}");
    out
}

// ---------------------------------------------------------------------------------------
// A. Collisions read before the refusal fixed point (round 1 of a refused round).

/// A macro writes a `static_assert`, a stayer `P` and a mover `Q` in one invocation:
/// round 1 refuses `macro_body` at the span (pinning `Q`), so the span is in no stayer
/// run and its `static_assert` reads as moving, against block 1's staying copy. After
/// the pin (round 2) the whole block stays and nothing collides.
#[test]
fn zz232d_round1_macro_span_spurious() {
    let x = "#pragma once\n\
             #define SM static_assert(sizeof(int) >= 2); struct P { int p; }; struct Q { int q; };\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
             namespace legacy { SM }\n\
             namespace legacy { constexpr int k() { return 1; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::P){2}.p + $(legacy::Q){3}.q + $(legacy::k)(); }\n";
    let files = [("x.h", x), ("m.cpp", m)];
    let r = zzd_rounds("zz232d_r1_macro", &files, &one("m.cpp"), "stay legacy::S\nstay legacy::P\n");
    // The same without the colliding copy in block 1: converges, and block 2 stays whole.
    let x2 = x.replace("struct S { int s; }; static_assert(sizeof(int) >= 2);", "struct S { int s; };");
    let files2 = [("x.h", x2.as_str()), ("m.cpp", m)];
    let r2 = zzd_rounds("zz232d_r1_macro_ctl", &files2, &one("m.cpp"), "stay legacy::S\nstay legacy::P\n");
    let c = run("zz232d_r1_macro_ctl_run", &files2, &one("m.cpp"), "stay legacy::S\nstay legacy::P\n");
    eprintln!("ctl blocks {:?}", c.blocks("x.h"));
    let _ = (r, r2);
}

/// Block-level: an owned included file's `Mixed` opening whose root is in the includer
/// refuses `include_split` (N2), so in round 1 its `static_assert` reads as moving.
#[test]
fn zz232d_round1_included_mixed_spurious() {
    let inc = "namespace inner { static_assert(sizeof(int) >= 2); struct P { int p; }; struct Q { int q; }; }\n";
    let x = "#pragma once\n\
             namespace legacy { namespace inner { static_assert(sizeof(int) >= 2); struct S { int s; }; } }\n\
             namespace legacy {\n#include \"pq.inc\"\n}\n\
             namespace legacy { constexpr int k() { return 1; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::inner::S){1}.s + $(legacy::inner::P){2}.p + $(legacy::inner::Q){3}.q + $(legacy::k)(); }\n";
    let files = [("pq.inc", inc), ("x.h", x), ("m.cpp", m)];
    let pol = "stay legacy::inner::S\nstay legacy::inner::P\n";
    let _ = zzd_rounds("zz232d_r1_inc", &files, &one("m.cpp"), pol);
    let x2 = x.replace("static_assert(sizeof(int) >= 2); struct S", "struct S");
    let files2 = [("pq.inc", inc), ("x.h", x2.as_str()), ("m.cpp", m)];
    let _ = zzd_rounds("zz232d_r1_inc_ctl", &files2, &one("m.cpp"), pol);
}

/// A true collision created only in round 2: block 2's copy reads as moving in round 1
/// (refused span) and as staying once `Q` is pinned; block 3's copy moves.
#[test]
fn zz232d_round2_true_collision() {
    let x = "#pragma once\n\
             #define SM static_assert(sizeof(int) >= 2); struct P { int p; }; struct Q { int q; };\n\
             namespace legacy { struct S { int s; }; }\n\
             namespace legacy { SM }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); constexpr int k() { return 1; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::P){2}.p + $(legacy::Q){3}.q + $(legacy::k)(); }\n";
    let files = [("x.h", x), ("m.cpp", m)];
    let r = zzd_rounds("zz232d_r2_true", &files, &one("m.cpp"), "stay legacy::S\nstay legacy::P\n");
    assert!(
        matches!(r.last(), Some(Err(e)) if e.contains("content_key_split")),
        "expected ContentKeySplit: {r:?}"
    );
}

// ---------------------------------------------------------------------------------------
// B. Side of an included opening that holds only unnamed units.

/// `in.inc` writes `namespace inner { static_assert(..); }` (no member): its own opening
/// has no stayer, so the fold reads it `AllMovers`; but its includer's block is
/// `AllStayers`, so its text stays in `legacy::inner`. A second copy in a moving block.
#[test]
fn zz232d_included_unnamed_only_opening_sa() {
    let inc = "namespace inner { static_assert(sizeof(int) >= 2); }\n";
    let x = "#pragma once\n\
             namespace legacy { struct S { int s; };\n#include \"in.inc\"\n}\n\
             namespace legacy { namespace inner { static_assert(sizeof(int) >= 2); struct M { int m; }; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::inner::M){2}.m; }\n";
    let files = [("in.inc", inc), ("x.h", x), ("m.cpp", m)];
    let rr = zzd_rounds("zz232d_inc_sa", &files, &one("m.cpp"), "stay legacy::S\n");
    if matches!(rr.last(), Some(Ok(_))) {
        let r = run("zz232d_inc_sa_run", &files, &one("m.cpp"), "stay legacy::S\n");
        eprintln!(
            "inc_sa: blocks x {:?}\nin {:?}\nkept {:?}\npost x:\n{}\npost in:\n{}",
            r.blocks("x.h"),
            r.blocks("in.inc"),
            r.out.stay_set.kept,
            post_of(&r, "x.h"),
            post_of(&r, "in.inc")
        );
    }
}

/// The same with a using-directive: the included copy stays (includer `AllStayers`), the
/// fold reads it moving; a moving user in `legacy::inner` and a staying user.
#[test]
fn zz232d_included_unnamed_only_opening_udir() {
    let inc = "namespace inner { using namespace ::ext; }\n";
    let x = "#pragma once\n\
             namespace ext { constexpr int h(int) { return 1; } }\n\
             constexpr int h(long) { return 2; }\n\
             namespace legacy { struct S { int s; };\n#include \"in.inc\"\n}\n\
             namespace legacy { namespace inner { using namespace ::ext; constexpr int k() { return h(1); } } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::inner::k)(); }\n";
    let files = [("in.inc", inc), ("x.h", x), ("m.cpp", m)];
    let rr = zzd_rounds("zz232d_inc_udir", &files, &one("m.cpp"), "stay legacy::S\n");
    if matches!(rr.last(), Some(Ok(_))) {
        let r = run("zz232d_inc_udir_run", &files, &one("m.cpp"), "stay legacy::S\n");
        eprintln!(
            "inc_udir: blocks x {:?}\nin {:?}\nkept {:?}\npost x:\n{}\npost in:\n{}",
            r.blocks("x.h"),
            r.blocks("in.inc"),
            r.out.stay_set.kept,
            post_of(&r, "x.h"),
            post_of(&r, "in.inc")
        );
    }
}

// ---------------------------------------------------------------------------------------
// C. Dependency copies, TU-local copies across files, macro copies.

/// A read-only copy of a `static_assert` in `legacy` and an owned copy that moves.
#[test]
fn zz232d_readonly_static_assert_copy() {
    let dep = "#pragma once\nnamespace legacy { static_assert(sizeof(int) >= 2); }\n";
    let x = "#pragma once\n#include \"dep/old.h\"\n\
             namespace legacy { static_assert(sizeof(int) >= 2); struct M { int m; }; }\n\
             namespace legacy { struct S { int s; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m; }\n";
    let files = [("dep/old.h", dep), ("x.h", x), ("m.cpp", m)];
    let rr = zzd_rounds("zz232d_ro_sa", &files, &one("m.cpp"), "stay legacy::S\n");
    if matches!(rr.last(), Some(Ok(_))) {
        let r = run("zz232d_ro_sa_run", &files, &one("m.cpp"), "stay legacy::S\n");
        eprintln!("ro_sa: kept {:?}\n{}", r.out.stay_set.kept, r.summary());
    }
}

/// TU-local `static_assert` copies (in unnamed namespaces) in two files of one TU: the
/// fold scopes the ids by file, so they do not collide.
#[test]
fn zz232d_tu_local_sa_two_files() {
    let x = "#pragma once\n\
             namespace legacy { namespace { static_assert(sizeof(int) >= 2); } struct S { int s; }; }\n";
    let y = "#pragma once\n#include \"x.h\"\n\
             namespace legacy { namespace { static_assert(sizeof(int) >= 2); } struct M { int m; }; }\n";
    let m = "#include \"y.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m; }\n";
    let files = [("x.h", x), ("y.h", y), ("m.cpp", m)];
    let rr = zzd_rounds("zz232d_tu_sa2", &files, &one("m.cpp"), "stay legacy::S\n");
    if matches!(rr.last(), Some(Ok(_))) {
        let r = run("zz232d_tu_sa2_run", &files, &one("m.cpp"), "stay legacy::S\n");
        eprintln!("tu_sa2: local {:?}\n{}", r.out.stay_set.local_kept, r.summary());
    }
}

/// A TU-local `static_assert` collision in ONE file: fix round 2 pinned it; now an error.
#[test]
fn zz232d_tu_local_sa_one_file_errors() {
    let x = "#pragma once\n\
             namespace legacy { namespace { static_assert(sizeof(int) >= 2); } struct S { int s; }; }\n\
             namespace legacy { namespace { static_assert(sizeof(int) >= 2); } struct M { int m; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m; }\n";
    let (s, mv) = content_key_split_error(
        "zz232d_tu_sa1",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    eprintln!("tu_sa1: staying {s:?} moving {mv:?}");
}

/// Copies written by one macro in two files.
#[test]
fn zz232d_macro_copies_two_files() {
    let d = "#pragma once\n#define SA static_assert(sizeof(int) >= 2);\n";
    let x = "#pragma once\n#include \"d.h\"\nnamespace legacy { SA struct S { int s; }; }\n";
    let y = "#pragma once\n#include \"x.h\"\nnamespace legacy { SA struct M { int m; }; }\n";
    let m = "#include \"y.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m; }\n";
    let (s, mv) = content_key_split_error(
        "zz232d_mac2",
        &[("d.h", d), ("x.h", x), ("y.h", y), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    eprintln!("mac2: staying {s:?} moving {mv:?}");
}

/// Two TUs, one owned header each, copies split: two observers.
#[test]
fn zz232d_two_tus_split() {
    let x = "#pragma once\nnamespace legacy { static_assert(sizeof(int) >= 2); struct S { int s; }; }\n";
    let y = "#pragma once\nnamespace legacy { static_assert(sizeof(int) >= 2); struct M { int m; }; }\n";
    let a = "#include \"x.h\"\nint a() { return $(legacy::S){1}.s; }\n";
    let b = "#include \"y.h\"\nint b() { return $(legacy::M){2}.m; }\n";
    let obs: [(&str, &[&str]); 2] = [("a.cpp", &[]), ("b.cpp", &[])];
    let (s, mv) = content_key_split_error(
        "zz232d_2tu",
        &[("x.h", x), ("y.h", y), ("a.cpp", a), ("b.cpp", b)],
        &obs,
        "stay legacy::S\n",
    );
    eprintln!("2tu: staying {s:?} moving {mv:?}");
}

/// B control: ONE copy only. `in.inc` (`namespace inner { static_assert(..); }`) is
/// included in a staying block; nothing else holds the `static_assert`.
#[test]
fn zz232d_included_unnamed_only_one_copy() {
    let inc = "namespace inner { static_assert(sizeof(int) >= 2); }\n";
    let x = "#pragma once\n\
             namespace legacy { struct S { int s; };\n#include \"in.inc\"\n}\n\
             namespace legacy { struct M { int m; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m; }\n";
    let files = [("in.inc", inc), ("x.h", x), ("m.cpp", m)];
    let _ = zzd_rounds("zz232d_inc_one", &files, &one("m.cpp"), "stay legacy::S\n");
    // The includer moves too: both readings agree.
    let _ = zzd_rounds("zz232d_inc_one_all_move", &files, &one("m.cpp"), "");
    // A directive alone, included in a staying block.
    let inc2 = "namespace inner { using namespace ::ext; }\n";
    let x2 = format!("#pragma once\nnamespace ext {{ struct E {{ int e; }}; }}\n{}", &x["#pragma once\n".len()..]);
    let files2 = [("in.inc", inc2), ("x.h", x2.as_str()), ("m.cpp", m)];
    let _ = zzd_rounds("zz232d_inc_one_udir", &files2, &one("m.cpp"), "stay legacy::S\n");
    // The include directly in `legacy` (no opening in the included file).
    let inc3 = "static_assert(sizeof(int) >= 2);\n";
    let files3 = [("in.inc", inc3), ("x.h", x), ("m.cpp", m)];
    let _ = zzd_rounds("zz232d_inc_one_flat", &files3, &one("m.cpp"), "stay legacy::S\n");
}

/// B: the included opening holds a member too (`T`, moving), the includer has a stayer.
#[test]
fn zz232d_included_opening_with_member() {
    let inc = "namespace inner { static_assert(sizeof(int) >= 2); struct T { int t; }; }\n";
    let x = "#pragma once\n\
             namespace legacy { struct S { int s; };\n#include \"in.inc\"\n}\n\
             namespace legacy { struct M { int m; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m + $(legacy::inner::T){3}.t; }\n";
    let files = [("in.inc", inc), ("x.h", x), ("m.cpp", m)];
    let _ = zzd_rounds("zz232d_inc_mem", &files, &one("m.cpp"), "stay legacy::S\n");
    let _ = zzd_rounds("zz232d_inc_mem_t", &files, &one("m.cpp"), "stay legacy::S\nstay legacy::inner::T\n");
}

/// The two spurious shapes through `run` (clang + verify): panics at the fold on this
/// head; under a mutant that ignores the collision check it shows the image and verify.
#[test]
fn zz232d_spurious_through_run() {
    let inc = "namespace inner { static_assert(sizeof(int) >= 2); }\n";
    let x = "#pragma once\n\
             namespace legacy { struct S { int s; };\n#include \"in.inc\"\n}\n\
             namespace legacy { struct M { int m; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m; }\n";
    let files = [("in.inc", inc), ("x.h", x), ("m.cpp", m)];
    let a = std::panic::catch_unwind(|| {
        let r = run("zz232d_spur_inc", &files, &one("m.cpp"), "stay legacy::S\n");
        format!("blocks in.inc {:?} x.h {:?}", r.blocks("in.inc"), r.blocks("x.h"))
    });
    eprintln!("zzd spur_inc: {:?}", a.as_ref().map_err(|e| e.downcast_ref::<String>().cloned()));
    let x2 = "#pragma once\n\
             #define SM static_assert(sizeof(int) >= 2); struct P { int p; }; struct Q { int q; };\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
             namespace legacy { SM }\n\
             namespace legacy { constexpr int k() { return 1; } }\n";
    let m2 = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::P){2}.p + $(legacy::Q){3}.q + $(legacy::k)(); }\n";
    let files2 = [("x.h", x2), ("m.cpp", m2)];
    let b = std::panic::catch_unwind(|| {
        let r = run("zz232d_spur_mac", &files2, &one("m.cpp"), "stay legacy::S\nstay legacy::P\n");
        format!("rounds {:?} blocks {:?}", r.rounds, r.blocks("x.h"))
    });
    eprintln!("zzd spur_mac: {:?}", b.as_ref().map_err(|e| e.downcast_ref::<String>().cloned()));
}
