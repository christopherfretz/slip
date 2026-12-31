//! Names in the argument of `preferred_type` on a bit-field. The front end parses it as a
//! type-id since Kiln WP-6602, so its names have rows like any other. LLVM writes the
//! attribute with `LLVM_PREFERRED_TYPE`, which is empty for a compiler that lacks it.
//!
//! GCC 13 and 14 ignore the attribute. They skip the argument of the standard form as
//! tokens, and read that of the GNU form as expressions: a lone identifier is one, a
//! qualified name of a type is none. The front end parses a type-id for a GCC command too.
use std::process::Command;

use super::one_pass::ONE_PASS;
use super::refused::{REJECTED_IMAGE, refused_for};
use super::wp438_judge::{run_switched, run_with_standard};
use super::wp584_compilers::published;
use super::wp636_stays::gccs;
use super::*;

const GNU: &str = "__attribute__((preferred_type(kind)))";
const STANDARD: &str = "[[clang::preferred_type(kind)]]";

/// The class `holder` stays and the enumeration `kind` moves.
const STAY: &str = "stay legacy::holder\n";

/// The site ladders and the engine.
const MODES: [&[&str]; 2] = [&["--site-ladders"], ONE_PASS];

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

fn source_with(attribute: &str) -> String {
    format!(
        "namespace legacy {{\nenum class kind {{ a, b }};\nstruct holder {{\n  {attribute} \
         unsigned bits : 3;\n}};\n}}\nint main() {{ legacy::holder h{{}}; \
         h.bits = unsigned(legacy::kind::b); return h.bits; }}\n"
    )
}

/// A run over `source`: its exit code, what it said and its summary. The compiler of the
/// database is GCC with `gxx`, else Clang.
fn run_for(
    root: &Path,
    gxx: bool,
    source: &str,
    policy: &str,
    options: &[&str],
    standard: &str,
) -> (i32, String, Value) {
    let configure = |db: &Path| {
        if gxx {
            let gcc = oracle::find_subject(&["g++-13", "g++"]).expect("a g++ on the PATH");
            let clang = oracle::oracle().as_command_word().to_str().unwrap();
            let raw = fs::read_to_string(db).unwrap();
            assert!(raw.contains(clang), "{raw}");
            fs::write(db, raw.replace(clang, gcc.path().to_str().unwrap())).unwrap();
        }
    };
    run_switched(root, "3", source, policy, &[], (options, standard), configure, None)
}

/// What Clang says to `file`; `Ok` if it accepts it.
fn clang(standard: &str, file: &Path) -> Result<(), String> {
    let mut clang = oracle::oracle().link();
    clang.args([&format!("-std={standard}"), "-Werror=unknown-attributes", "-fsyntax-only"]);
    let out = clang.arg(file).output().unwrap();
    if out.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&out.stderr).into_owned())
}

/// The value of `file` with each GCC, or what that GCC says if it rejects it.
fn gcc_values(standard: &str, root: &Path, file: &Path) -> Vec<Result<i32, String>> {
    let program = root.join("prog");
    let one = |mut gcc: Command| {
        gcc.args([&format!("-std={standard}"), "-w", "-o"]).arg(&program);
        let out = gcc.arg(file).output().unwrap();
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
        Ok(proc::program(&program).status().unwrap().code().unwrap())
    };
    let values: Vec<_> = gccs().map(one).collect();
    assert!(!values.is_empty());
    values
}

/// The class stays and the enumeration that the attribute names moves: the name is
/// respelled. Until Kiln WP-6602 it was not, and Clang rejected the published image. The
/// standard form is right for every compiler, whichever the database has. What GCC says to
/// the GNU form is in the known limit below.
#[test]
fn a_name_in_a_preferred_type_attribute_is_respelled() {
    for (form, attribute, gxx) in
        [("gnu", GNU, false), ("standard", STANDARD, false), ("standard-gxx", STANDARD, true)]
    {
        let main = source_with(attribute);
        for standard in STANDARDS {
            for (mode, options) in MODES.iter().enumerate() {
                let tag = format!("preferred-type-{form}-{mode}-{standard}");
                let root = test_root(&tag);
                let (code, said, summary) = run_for(&root, gxx, &main, STAY, options, standard);
                assert_eq!(code, 0, "{tag}: {said}");
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                let image = published(&root);
                let text = fs::read_to_string(&image).unwrap();
                assert!(text.contains("preferred_type(::acme::kind)"), "{tag}: {text}");
                assert!(text.contains("unsigned(acme::kind::b)"), "{tag}: {text}");
                if attribute == STANDARD {
                    for value in gcc_values(standard, &root, &image) {
                        assert_eq!(value, Ok(1), "{tag}");
                    }
                }
                // An older Clang lacks the attribute.
                if clang(standard, &root.join("src/m.cpp")).is_ok() {
                    assert_eq!(clang(standard, &image), Ok(()), "{tag}");
                }
            }
        }
    }
}

/// KNOWN LIMIT, not wanted behaviour. GCC compiles the source and rejects the published
/// image: `::acme::kind` is no expression. Before Kiln WP-6602 the name was left as it was
/// written, which GCC accepts. This turns when the front end skips the argument for a GCC
/// command as GCC does. The comparison refuses the image that GCC rejects,
/// and only the option publishes it (WP-713 §5).
#[test]
fn wp860_known_limit_a_gnu_form_preferred_type_argument_is_respelled_for_gxx() {
    // digest accepts: see WP-1064.
    let _judge = one_pass::by_compiler();
    let refused = refused_for(REJECTED_IMAGE);
    let main = source_with(GNU);
    for standard in STANDARDS {
        for (mode, options) in MODES.iter().enumerate() {
            let tag = format!("wp860-preferred-type-gxx-{mode}-{standard}");
            let root = test_root(&tag);
            let (code, said, summary) = run_for(&root, true, &main, STAY, options, standard);
            assert_eq!(code, 0, "{tag}: {said}");
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            let image = published(&root);
            let text = fs::read_to_string(&image).unwrap();
            assert!(text.contains("preferred_type(::acme::kind)"), "{tag}: {text}");
            for value in gcc_values(standard, &root, &root.join("src/m.cpp")) {
                assert_eq!(value, Ok(1), "{tag}: the source");
            }
            for value in gcc_values(standard, &root, &image) {
                let said = value.expect_err(&tag);
                assert!(said.contains("expected primary-expression before"), "{tag}: {said}");
            }
        }
    }
    refused.runs(6);
}

/// KNOWN LOSS, not wanted behaviour. A name that nothing declares, in the attribute's
/// argument: GCC skips it and compiles the program. The front end reports it for a GCC
/// command too, so the run ends and publishes nothing; a judged run lists the unit
/// (WP-1028). Before Kiln WP-6602 it moved.
#[test]
fn wp860_known_loss_an_undeclared_name_in_a_preferred_type_attribute_ends_the_run() {
    let main = source_with("[[clang::preferred_type(nowhere)]]");
    for standard in STANDARDS {
        for (mode, options) in MODES.iter().enumerate() {
            let tag = format!("wp860-preferred-type-undeclared-{mode}-{standard}");
            let root = test_root(&tag);
            let (code, said, summary) = run_for(&root, true, &main, "", options, standard);
            assert_eq!(code, 1, "{tag}: {said}");
            let end = if options.contains(&"--judged-control") {
                ("conflicts", Some(1))
            } else {
                ("fold_error", None)
            };
            let stop = get_str(&summary, "stop_reason").unwrap();
            assert_eq!((stop, get_u64(&summary, "units_not_parsed")), end, "{tag}");
            assert!(said.contains("unknown type name 'nowhere'"), "{tag}: {said}");
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            assert_eq!(patch, "", "{tag}");
            for value in gcc_values(standard, &root, &root.join("src/m.cpp")) {
                assert_eq!(value, Ok(1), "{tag}: the source");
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
            let extra = [("h.h", header.as_str()), ("second.cpp", second)];
            let summary = run_with_standard(&root, "10", main, "", &extra, ONE_PASS, standard);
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
