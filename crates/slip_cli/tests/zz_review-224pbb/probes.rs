//! Re-check b of P-b FR1 (zz probes): Q2/Q3 at the harness, the header-first unit id
//! (one id for a.cpp's and b.cpp's `sf`): a split image must be rejected, under a name
//! target, a `kept` unit id and a `stay @<hex>` target alike.

use super::*;

const H: &str = "#pragma once\nnamespace legacy { static int sf(); int m(); }\n";
const A: &str = "#include \"h.h\"\nnamespace legacy { static int sf() { return 3; } int m() { return 2; } }\n\
                 int fa() { return legacy::sf() + legacy::m(); }\n";
const B: &str = "#include \"h.h\"\nnamespace legacy { static int sf() { return 7; } }\n\
                 int fb() { return legacy::sf(); }\n";

fn zz_img(name: &str, post: &[(&str, &str)], stays: &[&str], kept: &[slip_model::Digest]) -> (Outcome, String) {
    let pre = [("h.h", H), ("a.cpp", A), ("b.cpp", B)];
    let root = trees(name, &pre, post);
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
    eprintln!("zz {name}: {o:?}\n{declared}");
    (o, declared)
}

/// The unit ids `stay legacy::sf` binds in the pre-image of tree `name`.
fn zz_ids(name: &str) -> Vec<String> {
    let pre = [("h.h", H), ("a.cpp", A), ("b.cpp", B)];
    let root = trees(name, &pre, &pre);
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
fn zz_review224pbb_h_header_first_split_rejected() {
    // Wrong: b.cpp's `sf` moved, a.cpp's and the header's stayed.
    let a_post = "#include \"h.h\"\nnamespace legacy { static int sf() { return 3; } }\nnamespace acme { int m() { return 2; } }\n\
                  int fa() { return legacy::sf() + acme::m(); }\n";
    let h_post = "#pragma once\nnamespace legacy { static int sf(); }\nnamespace acme { int m(); }\n";
    let b_wrong = "#include \"h.h\"\nnamespace acme { static int sf() { return 7; } }\nint fb() { return acme::sf(); }\n";
    let b_right = B;
    // The same tree name for ids and images: a TU-local id hashes the absolute path.
    for (pn, b_img, want_reject) in [("wrong", b_wrong, true), ("right", b_right, false)] {
        let name = format!("zz-rb-h-hdr-first-{pn}");
        let ids = zz_ids(&name);
        eprintln!("zz {name}: ids {ids:?}");
        assert_eq!(ids.len(), 1, "one id, the header's: {ids:?}");
        let post = [("h.h", h_post), ("a.cpp", a_post), ("b.cpp", b_img)];
        let d = slip_model::Digest::from_hex(&ids[0]).unwrap();
        let at = format!("@{}", &ids[0][..16]);
        for (how, stays, kept) in [
            ("name", vec!["legacy::sf"], vec![]),
            ("kept", vec![], vec![d]),
            ("at", vec![at.as_str()], vec![]),
        ] {
            let (o, decl) = zz_img(&name, &post, &stays, &kept);
            eprintln!("zz {name} {how}: stayers {}", stayers(&decl));
            if want_reject {
                assert!(matches!(o, Outcome::Rejected(_)), "{name} {how}: {o:?}\n{decl}");
            } else {
                assert!(matches!(o, Outcome::Verified), "{name} {how}: {o:?}\n{decl}");
            }
        }
    }
}
