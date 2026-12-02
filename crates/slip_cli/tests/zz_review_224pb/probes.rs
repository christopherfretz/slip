//! Review of P-b (224r): harness-level probes of the bug class "a policy or declare
//! target bound by matching printed names instead of by the structured designator or
//! unit id". Each wrong image is checked with clang 19 separately (see the review).

use super::*;

const DEP: &str = "namespace dep { inline int f(double) { return 1; } inline int g(double) { return 1; }\n\
    struct T { int v = 3; }; struct O {}; inline int operator<<(O, int) { return 7; }\n\
    enum class E { Red = 5 }; template <class T> struct TT { int v = 3; }; }\n";

fn img(name: &str, pre: &[(&str, &str)], post: &[(&str, &str)], obs: &[(&str, &[&str])], stays: &[&str], kept: &[slip_model::Digest]) -> (Outcome, String) {
    let mut p: Vec<(&str, &str)> = vec![("dep/d.h", DEP)];
    p.extend_from_slice(pre);
    let mut q: Vec<(&str, &str)> = vec![("dep/d.h", DEP)];
    q.extend_from_slice(post);
    let root = trees(name, &p, &q);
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
    eprintln!("zz {name}: {o:?}\n{declared}");
    (o, declared)
}

fn one_a(name: &str, pre: &str, post: &str, stays: &[&str]) -> (Outcome, String) {
    img(name, &[("a.cpp", pre)], &[("a.cpp", post)], &[("a.cpp", &[])], stays, &[])
}

/// Re-export: `stay legacy::b::g`, the image moves b's using-declaration.
#[test]
fn zz_review224pb_h_reexport() {
    let pre = "#include \"dep/d.h\"\nnamespace legacy { namespace a { using dep::g; } namespace b { using a::g; int mb() { return 2; } } }\n\
               int u() { return legacy::b::g(1.5) + legacy::b::mb(); }\n";
    let post = "#include \"dep/d.h\"\nnamespace legacy { namespace a { using dep::g; } }\n\
                namespace acme { namespace b { using ::legacy::a::g; int mb() { return 2; } } }\n\
                int u() { return acme::b::g(1.5) + acme::b::mb(); }\n";
    let (o, _) = one_a("zz-pb-h-reexport", pre, post, &["legacy::b::g"]);
    assert!(matches!(o, Outcome::Rejected(_)), "{o:?}");
}

/// A using-declaration through a namespace alias; the image moves it.
#[test]
fn zz_review224pb_h_alias() {
    let pre = "#include \"dep/d.h\"\nnamespace legacy { namespace al = ::dep; using al::g; int m() { return 2; } }\n\
               int u() { return legacy::g(1.5) + legacy::m(); }\n";
    let post = "#include \"dep/d.h\"\nnamespace legacy { namespace al = ::dep; }\n\
                namespace acme { using ::legacy::al::g; int m() { return 2; } }\n\
                int u() { return acme::g(1.5) + acme::m(); }\n";
    let (o, _) = one_a("zz-pb-h-alias", pre, post, &["legacy::g"]);
    assert!(matches!(o, Outcome::Rejected(_)), "{o:?}");
}

/// A using-declaration of a class template; the image moves it.
#[test]
fn zz_review224pb_h_tt() {
    let pre = "#include \"dep/d.h\"\nnamespace legacy { using dep::TT; int m() { return 2; } }\n\
               int u() { return legacy::TT<int>{}.v + legacy::m(); }\n";
    let post = "#include \"dep/d.h\"\nnamespace acme { using dep::TT; int m() { return 2; } }\n\
                int u() { return acme::TT<int>{}.v + acme::m(); }\n";
    let (o, _) = one_a("zz-pb-h-tt", pre, post, &["legacy::TT"]);
    assert!(matches!(o, Outcome::Rejected(_)), "{o:?}");
}

/// A using-declaration inside `extern "C++" {}` in `legacy`; the image moves it.
#[test]
fn zz_review224pb_h_extern_cxx() {
    let pre = "#include \"dep/d.h\"\nnamespace legacy { extern \"C++\" { using dep::g; } int g(int) { return 0; } int m() { return 2; } }\n\
               int u() { return legacy::g(1.5) + legacy::m(); }\n";
    let post = "#include \"dep/d.h\"\nnamespace legacy { int g(int) { return 0; } }\n\
                namespace acme { extern \"C++\" { using dep::g; } int m() { return 2; } }\n\
                int u() { return acme::g(1.5) + acme::m(); }\n";
    let (o, d) = one_a("zz-pb-h-extern-cxx", pre, post, &["legacy::g"]);
    assert!(matches!(o, Outcome::Rejected(_)), "{o:?}");
    assert_eq!(stayers(&d), 2, "{d}");
}

/// C++20 `using dep::E::Red;` (a using-declarator naming an enumerator; not `using
/// enum`): `stay legacy::Red`; the image moves it.
#[test]
fn zz_review224pb_h_using_enumerator() {
    let pre = "#include \"dep/d.h\"\nnamespace legacy { using dep::E::Red; int m() { return 2; } }\n\
               int u() { return int(legacy::Red) + legacy::m(); }\n";
    let post = "#include \"dep/d.h\"\nnamespace acme { using dep::E::Red; int m() { return 2; } }\n\
                int u() { return int(acme::Red) + acme::m(); }\n";
    let (o, d) = one_a("zz-pb-h-using-enumerator", pre, post, &["legacy::Red"]);
    assert!(matches!(o, Outcome::Rejected(_)), "{o:?}");
    eprintln!("zz using-enumerator stayers {}", stayers(&d));
}

/// The same using-declaration in two TUs; the image moves b.cpp's only.
#[test]
fn zz_review224pb_h_two_tus() {
    let a = "#include \"dep/d.h\"\nnamespace legacy { using dep::g; int ma() { return 2; } }\n\
             int fa() { return legacy::g(1.5) + legacy::ma(); }\n";
    let b = "#include \"dep/d.h\"\nnamespace legacy { using dep::g; int mb() { return 3; } }\n\
             int fb() { return legacy::g(1.5) + legacy::mb(); }\n";
    let b_post = "#include \"dep/d.h\"\nnamespace acme { using dep::g; int mb() { return 3; } }\n\
                  int fb() { return acme::g(1.5) + acme::mb(); }\n";
    let a_post = "#include \"dep/d.h\"\nnamespace legacy { using dep::g; }\nnamespace acme { int ma() { return 2; } }\n\
                  int fa() { return legacy::g(1.5) + acme::ma(); }\n";
    let obs: [(&str, &[&str]); 2] = [("a.cpp", &[]), ("b.cpp", &[])];
    let (o, d) = img("zz-pb-h-two-tus", &[("a.cpp", a), ("b.cpp", b)], &[("a.cpp", a_post), ("b.cpp", b_post)], &obs, &["legacy::g"], &[]);
    assert!(matches!(o, Outcome::Rejected(_)), "{o:?}");
    eprintln!("zz two-tus stayers {}", stayers(&d));
}

/// A hidden friend and a block-scope extern of one name; the image moves the
/// namespace-scope definition the block extern names.
#[test]
fn zz_review224pb_h_friend_block() {
    let pre = "namespace legacy { struct S { friend int f(S) { return 4; } };\n\
               inline int h() { extern int f(double); return f(1.5); } int m() { return 2; } }\n\
               namespace legacy { int f(double) { return 5; } }\n\
               int u() { return f(legacy::S{}) + legacy::h() + legacy::m(); }\n";
    let post = "namespace legacy { struct S { friend int f(S) { return 4; } };\n\
                inline int h() { extern int f(double); return f(1.5); } }\n\
                namespace acme { int m() { return 2; } int f(double) { return 5; } }\n\
                int u() { return f(legacy::S{}) + legacy::h() + acme::m(); }\n";
    let (o, d) = one_a("zz-pb-h-friend-block", pre, post, &["legacy::f"]);
    assert!(matches!(o, Outcome::Rejected(_)), "{o:?}");
    eprintln!("zz friend-block stayers {}", stayers(&d));
}

/// `@` of TU-local units in two files: the planner keeps a.cpp's `counter` (its unit
/// id); the wrong image moves a.cpp's and keeps b.cpp's.
#[test]
fn zz_review224pb_h_tu_local_at() {
    let a = "namespace legacy { static int counter = 3; int ma() { return 2; } }\nint fa() { return legacy::counter + legacy::ma(); }\n";
    let b = "namespace legacy { static int counter = 7; }\nint fb() { return legacy::counter; }\n";
    let a_post = "namespace acme { static int counter = 3; int ma() { return 2; } }\nint fa() { return acme::counter + acme::ma(); }\n";
    let a_right = "namespace legacy { static int counter = 3; }\nnamespace acme { int ma() { return 2; } }\nint fa() { return legacy::counter + acme::ma(); }\n";
    let b_moved = "namespace acme { static int counter = 7; }\nint fb() { return acme::counter; }\n";
    let obs: [(&str, &[&str]); 2] = [("a.cpp", &[]), ("b.cpp", &[])];
    // The unit ids, from the pre-image's `slip units --name` (as the planner writes them),
    // over the very tree the image is verified in (a unit id hashes the file's path).
    for (pn, a_img, b_img) in [("a_moved", a_post, b), ("b_moved", a_right, b_moved)] {
        let name = format!("zz-pb-h-tu-local-at-{pn}");
        let root = trees(&name, &[("dep/d.h", DEP), ("a.cpp", a), ("b.cpp", b)], &[("dep/d.h", DEP), ("a.cpp", a_img), ("b.cpp", b_img)]);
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
        // For each id, exactly one of the two images is right; the other must be rejected.
        for (which, id) in ids.iter().enumerate() {
            let d = slip_model::Digest::from_hex(id).unwrap();
            let (o, decl) = img(&name, &[("a.cpp", a), ("b.cpp", b)], &[("a.cpp", a_img), ("b.cpp", b_img)], &obs, &[], &[d]);
            eprintln!("zz {name}: id #{which} ({}) {pn}: {o:?}\n{decl}", &id[..16]);
        }
    }
}

/// "One source" (design 224r §5) for TU-local units whose redeclaration chain spans a
/// header and a .cpp, and a using-declaration in an unnamed namespace: the fold's unit
/// ids and `slip units --name`'s must agree. FAILS at f894d5e95 (review 224-pb finding 1):
/// for `sf` and `an` the fold binds the header's unit id only, `slip units` three.
#[test]
fn zz_review224pb_h_parity_tu_local_header() {
    let h = "namespace dep2 { inline int ud(double) { return 1; } }\n\
             namespace legacy { static int sf(); namespace { int an(); using dep2::ud; } }\n";
    let a = "#include \"h.h\"\nnamespace legacy { static int sf() { return 3; } namespace { int an() { return 4; } } }\n\
             int ua() { return legacy::sf() + legacy::an() + legacy::ud(1.5); }\n";
    let b = "#include \"h.h\"\nnamespace legacy { static int sf() { return 5; } namespace { int an() { return 6; } } }\n\
             int ub() { return legacy::sf() + legacy::an() + legacy::ud(1.5); }\n";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let obs: [(&str, &[&str]); 2] = [("a.cpp", &[]), ("b.cpp", &[])];
    let targets = ["legacy::sf", "legacy::(anonymous namespace)::an", "legacy::(anonymous namespace)::ud"];
    let policy: String = targets.iter().flat_map(|t| ["stay ", *t, "\n"]).collect();
    cases::with_planner_bindings("zz_pb_parity_hdr", &files, &obs, &policy, |root, fold| {
        let base = common::work_root().join("verify-hook").join("zz-pb-parity-hdr");
        let _ = std::fs::remove_dir_all(&base);
        let post = base.join("post");
        std::fs::create_dir_all(&post).unwrap();
        std::fs::write(post.join("h.h"), "namespace acme {}\n").unwrap();
        for (f, _) in &obs {
            std::fs::write(post.join(f), "#include \"h.h\"\nint z() { return 0; }\n").unwrap();
        }
        let img = Image { pre: root, post: &post, observers: &obs, declared: "", kept_keys: &[], stays: &targets, std: "c++20" };
        let got = verify_cli::stay_bindings(&base.join("work"), &img).unwrap();
        let mut bad = Vec::new();
        for (t, binding) in &got {
            let mut want: Vec<String> = fold.iter().filter(|(f, _)| f == t).flat_map(|(_, u)| u.iter().map(ToString::to_string)).collect();
            want.sort();
            eprintln!("zz parity {t}: fold {want:?} units {binding:?}");
            let have = match binding {
                verify_cli::Binding::Name(v) => v.clone(),
                _ => Vec::new(),
            };
            if have != want {
                bad.push(t.to_string());
            }
        }
        assert!(bad.is_empty(), "fold and `slip units --name` disagree on {bad:?}");
    });
}
