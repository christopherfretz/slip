//! KNOWN LIMIT, not wanted behaviour (found with WP-800). A class stays, and the
//! enumeration that `preferred_type` names on one of its bit-fields moves. The
//! front end keeps no record of a name in that attribute's argument, so nothing
//! respells it and verify has no row for it. LLVM writes the attribute with
//! `LLVM_PREFERRED_TYPE`, which is empty for a compiler that lacks it.
//!
//! GCC 13 and 14 ignore the attribute, and there the image is right. Clang 18
//! or later rejects the image.
use super::refused::{REJECTED_IMAGE, refused_for};
use super::wp438_judge::run_with_standard;
use super::wp584_compilers::published;
use super::wp636_stays::gccs;
use super::*;

const MAIN: &str = "namespace legacy {
enum class kind { a, b };
struct holder {
  __attribute__((preferred_type(kind))) unsigned bits : 3;
};
}
int main() { legacy::holder h{}; h.bits = unsigned(legacy::kind::b); return h.bits; }
";

/// The ordinary run, the site ladders and the engine.
const MODES: [&[&str]; 3] = [&[], &["--site-ladders"], &["--judged-control"]];

#[test]
fn known_limit_a_name_in_a_preferred_type_attribute_is_not_respelled() {
    let refused = refused_for(REJECTED_IMAGE);
    for standard in ["c++17", "c++20", "c++23"] {
        for (mode, options) in MODES.iter().enumerate() {
            let tag = format!("preferred-type-{mode}-{standard}");
            let root = test_root(&tag);
            let stay = "stay legacy::holder\n";
            let summary = run_with_standard(&root, "3", MAIN, stay, &[], options, standard);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            let image = published(&root);
            let text = fs::read_to_string(&image).unwrap();
            assert!(text.contains("preferred_type(kind)"), "{tag}: {text}");
            assert!(text.contains("unsigned(acme::kind::b)"), "{tag}: {text}");
            let source = root.join("src/m.cpp");
            for mut gcc in gccs() {
                gcc.args([&format!("-std={standard}"), "-w", "-o"]).arg(root.join("prog"));
                let out = gcc.arg(&image).output().unwrap();
                assert!(out.status.success(), "{tag}: {}", String::from_utf8_lossy(&out.stderr));
                let code = proc::program(root.join("prog")).status().unwrap().code();
                assert_eq!(code, Some(1), "{tag}: {gcc:?}");
            }
            let clang = |file: &Path| {
                let mut clang = oracle::oracle().link();
                clang.args([&format!("-std={standard}"), "-Werror=unknown-attributes"]);
                let out = clang.arg("-fsyntax-only").arg(file).output().unwrap();
                (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
            };
            // An older Clang lacks the attribute.
            if clang(&source).0 {
                let (accepted, said) = clang(&image);
                assert!(!accepted && said.contains("unknown type name 'kind'"), "{tag}: {said}");
            }
        }
    }
    refused.runs(6);
}
