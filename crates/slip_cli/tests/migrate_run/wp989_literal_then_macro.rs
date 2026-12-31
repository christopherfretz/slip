//! WP-989, `kiln/spec/pp.md`, "Macro after a literal": a string literal with the name of a macro
//! right after it, as C headers from before C++11 have it. Reduced from real code.
use super::emitted_images::{Compiler, clang, gccs};
use super::equal_undecided::Case;
use super::kept_callee::apply;
use super::one_pass::by_digest;
use super::*;

const OPTIONS: [&str; 1] = ["--judged-control"];
const STANDARDS: [&str; 2] = ["c++17", "gnu++23"];
/// Stands for `-c`: the header is found as the program writes it, and no option is there
/// for the literal.
const FOUND: &str = "\"-Idep\",\"-c\"";
const HEADER: &str = "#define VFMT_LU \"lu\"
inline const char *vfmt_count_format() { return \"count %\"VFMT_LU\"\\n\"; }\n";
const SUFFIX: &str =
    "invalid suffix on literal; C++11 requires a space between literal and identifier";
const MAIN: &str = "#include \"vfmt.h\"
#include <cstdio>
namespace legacy { namespace proj { struct Counter { unsigned long n = 0; \
void print() const { std::printf(vfmt_count_format(), n); } }; } }
int main() { legacy::proj::Counter c; c.print(); }\n";

fn case(tag: &str, header: &str) -> Case {
    Case::new(&format!("wp989-{tag}"), &[("dep/vfmt.h", header), ("m.cpp", MAIN)])
}

/// What the program in `src` prints.
fn printed(compiler: &Compiler, standard: &str, root: &Path) -> String {
    let (src, program) = (root.join("src"), root.join("prog"));
    let mut build = (compiler.build)();
    build.arg(format!("-std={standard}")).arg("-I").arg(src.join("dep")).arg(src.join("m.cpp"));
    let out = build.arg("-o").arg(&program).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let out = proc::program(&program).output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

/// The front end reads the header as g++ does, the name as a macro of its own. The run
/// publishes, and the image prints what the source prints.
#[test]
fn wp989_a_macro_right_after_a_literal_is_read() {
    let _judge = by_digest();
    for compiler in gccs("a macro right after a literal") {
        for standard in STANDARDS {
            let case = case("macro", HEADER);
            let (code, out, ran) = case.run_beside(&compiler, standard, &OPTIONS, FOUND, &[]);
            assert_eq!(code, 0, "{}: {out}", ran.at);
            assert_eq!(get_str(&ran.summary, "stop_reason"), Some("refusal_free"), "{}", ran.at);
            assert!(ran.patch.contains("+namespace acme { namespace proj {"), "{}", ran.patch);
            assert!(ran.patch.contains("+int main() { acme::proj::Counter c;"), "{}", ran.patch);
            assert!(!ran.patch.contains("vfmt.h\t"), "{}: {}", ran.at, ran.patch);
            assert_eq!(printed(&compiler, standard, &ran.root), "count 0\n", "{}", ran.at);
            apply(&ran.root);
            assert_eq!(printed(&compiler, standard, &ran.root), "count 0\n", "{}", ran.at);
        }
    }
}

/// Clang refuses the header as an error, in the source too. The compiled comparison asks
/// it where it is the compiler of the command, and nothing is published.
#[test]
fn wp989_where_clang_compiles_the_source_is_refused() {
    // digest accepts: see WP-1063.
    for standard in STANDARDS {
        let case = case("clang", HEADER);
        let (code, out, ran) = case.run_beside(&clang(), standard, &OPTIONS, FOUND, &[]);
        assert_eq!((code, &*ran.patch), (1, ""), "{}: {out}", ran.at);
        let words = format!("source: does not compile: dep/vfmt.h:2:58: error: {SUFFIX}");
        assert!(out.contains(&words), "{}: {out}", ran.at);
    }
}

/// The condition is a macro defined there whose name does not start with `_` and is no
/// standard literal suffix (s, sv, h, min, ms, us, ns, il, i; from C++20 d, y); g++ accepts
/// it, Clang does not. A macro such as `__FILE__`, `__PRI64_PREFIX` or `h` is still read as a
/// suffix, so the unit is refused. If no macro is defined there, the front end has an error,
/// as g++ has: the name is taken as the suffix of the literal.
#[test]
fn wp989_a_name_that_is_no_macro_is_an_error() {
    let _judge = by_digest();
    let header = HEADER.replace("#define VFMT_LU", "#define VFMT_LX");
    for compiler in gccs("a name that is no macro right after a literal") {
        for standard in STANDARDS {
            let case = case("no-macro", &header);
            let (code, out, ran) = case.run_beside(&compiler, standard, &OPTIONS, FOUND, &[]);
            assert_eq!((code, &*ran.patch), (1, ""), "{}: {out}", ran.at);
            // The unit is an item of the list (WP-1028).
            assert_eq!(get_str(&ran.summary, "stop_reason"), Some("conflicts"), "{}", ran.at);
            assert_eq!(get_u64(&ran.summary, "units_not_parsed"), Some(1), "{}", ran.at);
            assert!(out.contains(&format!("/m.cpp: dep/vfmt.h:2:58: {SUFFIX}")), "{out}");
            let mut build = (compiler.build)();
            build.arg(format!("-std={standard}")).args(["-fsyntax-only", "-Idep", "m.cpp"]);
            let ended = build.current_dir(ran.root.join("src")).output().unwrap();
            assert!(!ended.status.success(), "{}", ran.at);
        }
    }
}
