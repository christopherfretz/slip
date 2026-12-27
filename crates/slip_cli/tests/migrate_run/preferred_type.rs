//! Names in the argument of `preferred_type` on a bit-field. The front end parses it as a
//! type-id since Kiln WP-6602, so its names have rows like any other. LLVM writes the
//! attribute with `LLVM_PREFERRED_TYPE`, which is empty for a compiler that lacks it.
//!
//! GCC 13 and 14 ignore the attribute, so only Clang judges the name.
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

/// The class stays and the enumeration that the attribute names moves: the name is
/// respelled. Until Kiln WP-6602 it was not, and Clang rejected the published image.
#[test]
fn a_name_in_a_preferred_type_attribute_is_respelled() {
    for standard in ["c++17", "c++20", "c++23"] {
        for (mode, options) in MODES.iter().enumerate() {
            let tag = format!("preferred-type-{mode}-{standard}");
            let root = test_root(&tag);
            let stay = "stay legacy::holder\n";
            let summary = run_with_standard(&root, "3", MAIN, stay, &[], options, standard);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            let image = published(&root);
            let text = fs::read_to_string(&image).unwrap();
            assert!(text.contains("preferred_type(::acme::kind)"), "{tag}: {text}");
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
                assert!(accepted, "{tag}: {said}");
            }
        }
    }
}

/// The attribute's argument is a type-id for the front end since Kiln WP-6602
/// (`kiln/spec/ast.md` §18.8). The class and the enumeration that the attribute names move
/// together, in a header that two units read. The run publishes, an unqualified name
/// is left as it is, a qualified one follows its enumeration, and Clang accepts both
/// units of the image without a warning about the attribute.
#[test]
fn wp860_a_type_named_in_preferred_type_moves_with_its_class() {
    for (name, written, image) in [
        ("unqualified", "preferred_type(E)", "preferred_type(E)"),
        ("qualified", "preferred_type(legacy::E)", "preferred_type(acme::E)"),
    ] {
        let header = format!(
            "#pragma once\nnamespace legacy {{\nenum E {{ a, b }};\n\
             struct S {{ [[clang::{written}]] unsigned f : 2; }};\n}}\n"
        );
        let main = "#include \"h.h\"\nint second(legacy::S s);\n\
                    int main() { legacy::S s{legacy::b}; return second(s); }\n";
        let second =
            "#include \"h.h\"\nint second(legacy::S s) { return s.f == legacy::b ? 7 : 1; }\n";
        for standard in ["c++17", "c++20", "c++23"] {
            let tag = format!("wp860-preferred-type-{name}-{standard}");
            let root = test_root(&tag);
            let options = ["--judged-control", "--closed-world"];
            let extra = [("h.h", header.as_str()), ("second.cpp", second)];
            let summary = run_with_standard(&root, "10", main, "", &extra, &options, standard);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            let patch = fs::read_to_string(root.join("final.patch")).unwrap();
            assert!(patch.contains("+namespace acme {"), "{tag}: {patch}");
            assert!(patch.contains("+int second(acme::S s) {"), "{tag}: {patch}");
            assert!(patch.contains(image), "{tag}: {patch}");
            assert_eq!(
                patch.contains(&format!("+struct S {{ [[clang::{image}")),
                name == "qualified"
            );
            let (src, vfs) = (root.join("src"), root.join("vfs.json"));
            for vfs in [None, Some(&vfs)] {
                let mut clang = oracle::oracle().link();
                clang.args([&format!("-std={standard}"), "-Werror"]);
                if let Some(vfs) = vfs {
                    clang.arg("-ivfsoverlay").arg(vfs);
                }
                clang.arg(src.join("m.cpp")).arg(src.join("second.cpp"));
                let out = clang.arg("-o").arg(root.join("prog")).output().unwrap();
                assert!(out.status.success(), "{tag}: {}", String::from_utf8_lossy(&out.stderr));
                let code = proc::program(root.join("prog")).status().unwrap().code();
                assert_eq!(code, Some(7), "{tag}");
            }
        }
    }
}
