//! Re-check b of PR #83 (WP-233 FR1), reviewer probe, not for merge: keep the libc++
//! KM1 images for a clang 19 proof.
use super::*;

#[test]
fn zz_review233b_km1_libcxx_keep_images() {
    let base = "template <class C_, class I_, I_ E_>\nstruct base_ {\n  using char_type = C_;\n  static I_ eof() { return E_; }\n};\n";
    let libcxx_def = format!(
        "#include \"fwd.h\"\nnamespace legacy {{\ntemplate <> struct C<char> {{ static int f() {{ return 1; }} }};\n{base}}}\n"
    );
    let m = "#include \"x.h\"\nint main() { return $(legacy::C)<char>::f() == 1 && $(legacy::base_)<char, int, -1>::eof() == -1 ? 0 : 1; }\n";
    let keep = std::path::PathBuf::from(std::env::var("ZZ233B_KEEP").expect("ZZ233B_KEEP"));
    for (pn, pol) in [("none", ""), ("stay_c", "stay legacy::C\n"), ("stay_base", "stay legacy::base_\n")] {
        let fs = [("fwd.h", KM1_FWD), ("x.h", libcxx_def.as_str()), ("m.cpp", m)];
        let done = run(&format!("zz233b_km1_libcxx_{pn}"), &fs, &one("m.cpp"), pol);
        let d = keep.join(pn);
        for side in ["pre", "post"] {
            std::fs::create_dir_all(d.join(side)).unwrap();
        }
        for (rel, pre, _) in &done.fx.sources {
            std::fs::write(d.join("pre").join(rel), pre).unwrap();
            let post = std::fs::read_to_string(done.fx.tree.root().join("zz_post").join(rel)).unwrap();
            std::fs::write(d.join("post").join(rel), post).unwrap();
        }
        eprintln!("zz233b {pn}:\n{}", done.summary());
    }
}
