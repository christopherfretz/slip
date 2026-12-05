//! The review of P-b (224r), landed as permanent tests in its fix round ("every finding
//! stays a test"): harness-level probes of the bug classes "a policy or declare target
//! bound by matching printed names instead of by the structured designator or unit id"
//! and "a target bound by something other than the one structured unit-id source". Each
//! wrong image is proved wrong with clang 19 (pre and post exit codes, or the post
//! diagnostic, in the doc of its test), and verify rejects it.

use super::*;

const DEP: &str = "namespace dep { inline int f(double) { return 1; } inline int g(double) { return 1; }\n\
    struct T { int v = 3; }; struct O {}; inline int operator<<(O, int) { return 7; }\n\
    enum class E { Red = 5 }; template <class T> struct TT { int v = 3; }; }\n";

fn img(
    name: &str,
    pre: &[(&str, &str)],
    post: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    stays: &[&str],
    kept: &[slip_model::Digest],
) -> (Outcome, String) {
    let mut p: Vec<(&str, &str)> = vec![("dep/d.h", DEP)];
    p.extend_from_slice(pre);
    let mut q: Vec<(&str, &str)> = vec![("dep/d.h", DEP)];
    q.extend_from_slice(post);
    let root = trees(name, &p, &q);
    img_in(name, &root, obs, stays, kept)
}

fn img_in(
    name: &str,
    root: &Path,
    obs: &[(&str, &[&str])],
    stays: &[&str],
    kept: &[slip_model::Digest],
) -> (Outcome, String) {
    let (pp, qq, work) = (root.join("pre"), root.join("post"), root.join("work"));
    let image = Image {
        pre: &pp,
        post: &qq,
        observers: obs,
        declared: "relocate legacy => :: acme\n",
        kept_keys: kept,
        stays,
        std: "c++20",
    };
    let o = verify_cli::try_verify(&verify_cli::slip_bin(), &work, &image)
        .unwrap_or_else(|e| Outcome::Failed(format!("the run failed: {e}")));
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap_or_default();
    eprintln!("pb-review {name}: {o:?}\n{declared}");
    (o, declared)
}

fn one_a(name: &str, pre: &str, post: &str, stays: &[&str]) -> (Outcome, String) {
    img(name, &[("a.cpp", pre)], &[("a.cpp", post)], &[("a.cpp", &[])], stays, &[])
}

/// Re-export: `stay legacy::b::g`, the image moves b's using-declaration.
/// clang 19, a dependency's `legacy::b::g(1.5)`: pre 1; post "no member named 'b' in
/// namespace 'legacy'".
#[test]
fn pb_review_h_reexport() {
    let pre = "#include \"dep/d.h\"\nnamespace legacy { namespace a { using dep::g; } namespace b { using a::g; int mb() { return 2; } } }\n\
               int u() { return legacy::b::g(1.5) + legacy::b::mb(); }\n";
    let post = "#include \"dep/d.h\"\nnamespace legacy { namespace a { using dep::g; } }\n\
                namespace acme { namespace b { using ::legacy::a::g; int mb() { return 2; } } }\n\
                int u() { return acme::b::g(1.5) + acme::b::mb(); }\n";
    let (o, _) = one_a("pb-rev-h-reexport", pre, post, &["legacy::b::g"]);
    assert!(matches!(o, Outcome::Rejected(_)), "{o:?}");
}

/// A using-declaration through a namespace alias; the image moves it.
/// clang 19, a dependency's `legacy::g(1.5)`: pre 1; post "no member named 'g' in
/// namespace 'legacy'".
#[test]
fn pb_review_h_alias() {
    let pre = "#include \"dep/d.h\"\nnamespace legacy { namespace al = ::dep; using al::g; int m() { return 2; } }\n\
               int u() { return legacy::g(1.5) + legacy::m(); }\n";
    let post = "#include \"dep/d.h\"\nnamespace legacy { namespace al = ::dep; }\n\
                namespace acme { using ::legacy::al::g; int m() { return 2; } }\n\
                int u() { return acme::g(1.5) + acme::m(); }\n";
    let (o, _) = one_a("pb-rev-h-alias", pre, post, &["legacy::g"]);
    assert!(matches!(o, Outcome::Rejected(_)), "{o:?}");
}

/// A using-declaration of a class template; the image moves it.
/// clang 19, a dependency's `legacy::TT<int>{}.v`: pre 3; post "use of undeclared
/// identifier 'legacy'".
#[test]
fn pb_review_h_tt() {
    let pre = "#include \"dep/d.h\"\nnamespace legacy { using dep::TT; int m() { return 2; } }\n\
               int u() { return legacy::TT<int>{}.v + legacy::m(); }\n";
    let post = "#include \"dep/d.h\"\nnamespace acme { using dep::TT; int m() { return 2; } }\n\
                int u() { return acme::TT<int>{}.v + acme::m(); }\n";
    let (o, _) = one_a("pb-rev-h-tt", pre, post, &["legacy::TT"]);
    assert!(matches!(o, Outcome::Rejected(_)), "{o:?}");
}

/// A using-declaration inside `extern "C++" {}` in `legacy`; the image moves it.
/// clang 19, a dependency's `legacy::g(1.5)`: pre 1, post 0, a silent change (the call
/// converts to `legacy::g(int)`). Two stayers: the using-declaration and `g(int)`.
#[test]
fn pb_review_h_extern_cxx() {
    let pre = "#include \"dep/d.h\"\nnamespace legacy { extern \"C++\" { using dep::g; } int g(int) { return 0; } int m() { return 2; } }\n\
               int u() { return legacy::g(1.5) + legacy::m(); }\n";
    let post = "#include \"dep/d.h\"\nnamespace legacy { int g(int) { return 0; } }\n\
                namespace acme { extern \"C++\" { using dep::g; } int m() { return 2; } }\n\
                int u() { return acme::g(1.5) + acme::m(); }\n";
    let (o, d) = one_a("pb-rev-h-extern-cxx", pre, post, &["legacy::g"]);
    assert!(matches!(o, Outcome::Rejected(_)), "{o:?}");
    assert_eq!(stayers(&d), 2, "{d}");
}

/// C++20 `using dep::E::Red;` (a using-declarator naming an enumerator; not `using
/// enum`): `stay legacy::Red`; the image moves it.
/// clang 19, a dependency's `int(legacy::Red)`: pre 5; post "use of undeclared identifier
/// 'legacy'".
#[test]
fn pb_review_h_using_enumerator() {
    let pre = "#include \"dep/d.h\"\nnamespace legacy { using dep::E::Red; int m() { return 2; } }\n\
               int u() { return int(legacy::Red) + legacy::m(); }\n";
    let post = "#include \"dep/d.h\"\nnamespace acme { using dep::E::Red; int m() { return 2; } }\n\
                int u() { return int(acme::Red) + acme::m(); }\n";
    let (o, d) = one_a("pb-rev-h-using-enumerator", pre, post, &["legacy::Red"]);
    assert!(matches!(o, Outcome::Rejected(_)), "{o:?}");
    eprintln!("pb-review using-enumerator stayers {}", stayers(&d));
}

/// The same using-declaration in two TUs; the image moves b.cpp's only.
/// clang 19, a dependency's `legacy::g(1.5)` in b.cpp's TU: pre 1; post "use of
/// undeclared identifier 'legacy'".
#[test]
fn pb_review_h_two_tus() {
    let a = "#include \"dep/d.h\"\nnamespace legacy { using dep::g; int ma() { return 2; } }\n\
             int fa() { return legacy::g(1.5) + legacy::ma(); }\n";
    let b = "#include \"dep/d.h\"\nnamespace legacy { using dep::g; int mb() { return 3; } }\n\
             int fb() { return legacy::g(1.5) + legacy::mb(); }\n";
    let b_post = "#include \"dep/d.h\"\nnamespace acme { using dep::g; int mb() { return 3; } }\n\
                  int fb() { return acme::g(1.5) + acme::mb(); }\n";
    let a_post = "#include \"dep/d.h\"\nnamespace legacy { using dep::g; }\nnamespace acme { int ma() { return 2; } }\n\
                  int fa() { return legacy::g(1.5) + acme::ma(); }\n";
    let obs: [(&str, &[&str]); 2] = [("a.cpp", &[]), ("b.cpp", &[])];
    let (o, d) = img(
        "pb-rev-h-two-tus",
        &[("a.cpp", a), ("b.cpp", b)],
        &[("a.cpp", a_post), ("b.cpp", b_post)],
        &obs,
        &["legacy::g"],
        &[],
    );
    assert!(matches!(o, Outcome::Rejected(_)), "{o:?}");
    eprintln!("pb-review two-tus stayers {}", stayers(&d));
}

/// A hidden friend and a block-scope extern of one name; the image moves the
/// namespace-scope definition the block extern names.
/// clang 19, a dependency's `legacy::f(1.5)`: pre 5; post "no member named 'f' in
/// namespace 'legacy'".
#[test]
fn pb_review_h_friend_block() {
    let pre = "namespace legacy { struct S { friend int f(S) { return 4; } };\n\
               inline int h() { extern int f(double); return f(1.5); } int m() { return 2; } }\n\
               namespace legacy { int f(double) { return 5; } }\n\
               int u() { return f(legacy::S{}) + legacy::h() + legacy::m(); }\n";
    let post = "namespace legacy { struct S { friend int f(S) { return 4; } };\n\
                inline int h() { extern int f(double); return f(1.5); } }\n\
                namespace acme { int m() { return 2; } int f(double) { return 5; } }\n\
                int u() { return f(legacy::S{}) + legacy::h() + acme::m(); }\n";
    let (o, d) = one_a("pb-rev-h-friend-block", pre, post, &["legacy::f"]);
    assert!(matches!(o, Outcome::Rejected(_)), "{o:?}");
    eprintln!("pb-review friend-block stayers {}", stayers(&d));
}

/// Known limit (review of P-b, finding 5; `spec/verify.md` §2.3): verify cannot split
/// the TU-local units of one `KeyId` across files. `slip declare`'s `stayer @<unit id>`
/// line carries the `KeyId`, so keeping a.cpp's `counter` (its unit id, as the planner
/// writes it) keeps both, and every image that moves either is rejected: the two wrong
/// ones and the two right ones alike (keep a.cpp's and move b.cpp's, or the reverse).
/// It fails closed. clang 19: each image compiles and runs to the pre-image's exit code
/// for the right pairing only. Lifting the limit is a change of `stayer` lines (one
/// per unit id), not of this test's expectations for the wrong images.
#[test]
fn known_limit_tu_local_at_split_across_files_rejected() {
    let a = "namespace legacy { static int counter = 3; int ma() { return 2; } }\nint fa() { return legacy::counter + legacy::ma(); }\n";
    let b = "namespace legacy { static int counter = 7; }\nint fb() { return legacy::counter; }\n";
    let a_post = "namespace acme { static int counter = 3; int ma() { return 2; } }\nint fa() { return acme::counter + acme::ma(); }\n";
    let a_right = "namespace legacy { static int counter = 3; }\nnamespace acme { int ma() { return 2; } }\nint fa() { return legacy::counter + acme::ma(); }\n";
    let b_moved =
        "namespace acme { static int counter = 7; }\nint fb() { return acme::counter; }\n";
    let obs: [(&str, &[&str]); 2] = [("a.cpp", &[]), ("b.cpp", &[])];
    // The unit ids, from the pre-image's `slip units --name` (as the planner writes them),
    // over the very tree the image is verified in (a unit id hashes the file's path).
    for (pn, a_img, b_img) in [("a_moved", a_post, b), ("b_moved", a_right, b_moved)] {
        let name = format!("pb-rev-h-tu-local-at-{pn}");
        let root = trees(
            &name,
            &[("dep/d.h", DEP), ("a.cpp", a), ("b.cpp", b)],
            &[("dep/d.h", DEP), ("a.cpp", a_img), ("b.cpp", b_img)],
        );
        let image = Image {
            pre: &root.join("pre"),
            post: &root.join("post"),
            observers: &obs,
            declared: "",
            kept_keys: &[],
            stays: &["legacy::counter"],
            std: "c++20",
        };
        let bound = verify_cli::stay_bindings(&root.join("work"), &image).unwrap();
        let ids: Vec<String> = match &bound[0].1 {
            verify_cli::Binding::Name(ids) => ids.clone(),
            o => panic!("{o:?}"),
        };
        assert_eq!(ids.len(), 2, "{ids:?}");
        for id in &ids {
            let d = slip_model::Digest::from_hex(id).unwrap();
            let (o, decl) = img_in(&name, &root, &obs, &[], &[d]);
            assert!(matches!(o, Outcome::Rejected(_)), "{name} {}: {o:?}\n{decl}", &id[..16]);
            // One `stayer` line, the `KeyId`'s: both `counter`s are kept.
            assert_eq!(stayers(&decl), 1, "{decl}");
        }
    }
}

// Re-check b of P-b fix round 1 (the reviewer's Q2/Q3 harness probe, landed as a
// permanent test): the header-first unit id (one id for a.cpp's and b.cpp's `sf`). The
// wrong image moves b.cpp's definition alone: clang 19, a dependency call
// `legacy::sf()` in b.cpp's TU exits 7 before, and after does not link (an
// internal-linkage function used but not defined). It must be rejected under a name
// target, a `kept` unit id and a `stay @<hex>` target alike; the right image verifies.

const RB_H: &str = "#pragma once\nnamespace legacy { static int sf(); int m(); }\n";
const RB_A: &str = "#include \"h.h\"\nnamespace legacy { static int sf() { return 3; } int m() { return 2; } }\n\
                 int fa() { return legacy::sf() + legacy::m(); }\n";
const RB_B: &str = "#include \"h.h\"\nnamespace legacy { static int sf() { return 7; } }\n\
                 int fb() { return legacy::sf(); }\n";

fn rb_img(
    name: &str,
    root: &Path,
    stays: &[&str],
    kept: &[slip_model::Digest],
) -> (Outcome, String) {
    let obs: [(&str, &[&str]); 2] = [("a.cpp", &[]), ("b.cpp", &[])];
    let (pp, qq, work) = (root.join("pre"), root.join("post"), root.join("work"));
    let image = Image {
        pre: &pp,
        post: &qq,
        observers: &obs,
        declared: "relocate legacy => :: acme\n",
        kept_keys: kept,
        stays,
        std: "c++20",
    };
    let o = verify_cli::try_verify(&verify_cli::slip_bin(), &work, &image)
        .unwrap_or_else(|e| Outcome::Failed(format!("the run failed: {e}")));
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap_or_default();
    eprintln!("pb-recheck-b {name}: {o:?}\n{declared}");
    (o, declared)
}

/// The unit ids `stay legacy::sf` binds in the pre-image of `root`.
fn rb_ids(root: &Path) -> Vec<String> {
    let obs: [(&str, &[&str]); 2] = [("a.cpp", &[]), ("b.cpp", &[])];
    let image = Image {
        pre: &root.join("pre"),
        post: &root.join("post"),
        observers: &obs,
        declared: "",
        kept_keys: &[],
        stays: &["legacy::sf"],
        std: "c++20",
    };
    let bound = verify_cli::stay_bindings(&root.join("work"), &image).unwrap();
    match &bound[0].1 {
        verify_cli::Binding::Name(ids) => ids.clone(),
        o => panic!("{o:?}"),
    }
}

#[test]
fn pb_recheck_b_h_header_first_split_rejected() {
    // Wrong: b.cpp's `sf` moved, a.cpp's and the header's stayed.
    let a_post = "#include \"h.h\"\nnamespace legacy { static int sf() { return 3; } }\nnamespace acme { int m() { return 2; } }\n\
                  int fa() { return legacy::sf() + acme::m(); }\n";
    let h_post =
        "#pragma once\nnamespace legacy { static int sf(); }\nnamespace acme { int m(); }\n";
    let b_wrong = "#include \"h.h\"\nnamespace acme { static int sf() { return 7; } }\nint fb() { return acme::sf(); }\n";
    let b_right = RB_B;
    // Keep the same pre-image for the ID lookup and verify. A TU-local ID hashes its path.
    for (pn, b_img, want_reject) in [("wrong", b_wrong, true), ("right", b_right, false)] {
        let name = format!("pb-rb-h-hdr-first-{pn}");
        let pre = [("h.h", RB_H), ("a.cpp", RB_A), ("b.cpp", RB_B)];
        let root = trees(&name, &pre, &pre);
        let ids = rb_ids(&root);
        eprintln!("pb-recheck-b {name}: ids {ids:?}");
        assert_eq!(ids.len(), 1, "one id, the header's: {ids:?}");
        for (rel, text) in [("h.h", h_post), ("a.cpp", a_post), ("b.cpp", b_img)] {
            std::fs::write(root.join("post").join(rel), text).unwrap();
        }
        let d = slip_model::Digest::from_hex(&ids[0]).unwrap();
        let at = format!("@{}", &ids[0][..16]);
        for (how, stays, kept) in [
            ("name", vec!["legacy::sf"], vec![]),
            ("kept", vec![], vec![d]),
            ("at", vec![at.as_str()], vec![]),
        ] {
            let (o, decl) = rb_img(&name, &root, &stays, &kept);
            eprintln!("pb-recheck-b {name} {how}: stayers {}", stayers(&decl));
            if want_reject {
                assert!(matches!(o, Outcome::Rejected(_)), "{name} {how}: {o:?}\n{decl}");
            } else {
                assert!(matches!(o, Outcome::Verified), "{name} {how}: {o:?}\n{decl}");
            }
        }
    }
}
