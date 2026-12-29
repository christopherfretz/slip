//! Changed strings in dependent calls, with the judged engine and in the
//! other modes: the wrong twins, and right images that the engine still
//! rejects (`spec/verify.md` §4.4).
use super::built::{gcc, with_linker};
use super::wp438_judge::run_with_standard;
use super::wp571_split::LADDERS;
use super::wp584_control::migrate;
use super::wp636_stays::causes;
use super::*;
use std::process::Command;

const JUDGED: &[&str] = &["--judged-control"];

/// The program returns 49 or 24 with the text of the argument unchanged.
fn program(prelude: &str, call: &str) -> String {
    format!(
        "namespace legacy {{ struct S {{ const char *p; S(const char *q) : p(q) {{}} }}; }}
template <class HE> int hw(legacy::S s) {{ return s.p[0]; }}
{prelude}
template <class T> struct P {{ int run() {{ return {call}; }} }};
int main() {{ return P<int>().run(); }}
"
    )
}

/// With the engine the class stays for the changed string, and nothing is left
/// to move (WP-636). The ladder loop publishes with the string unchanged and
/// an alias for the old name.
fn keeps_the_string(name: &str, prelude: &str, value: i32) {
    let source = program(prelude, "ONE(hw<T>(legacy::S(\"123\")))");
    let engine = migrate(&format!("wp526-engine-{name}-engine"), &source, &[], "", JUDGED, None);
    assert!(engine.patch.is_empty(), "{name}: {}", engine.patch);
    assert_eq!(engine.stop(), "base_verified", "{name}: {:?}", engine.summary);
    let stay = "refuted_name: legacy::S";
    assert_eq!(causes(&engine.root, &engine.summary), [stay], "{name}");
    assert_eq!(engine.code, value, "{name}");
    let ladders = migrate(&format!("wp526-engine-{name}-ladders"), &source, &[], "", LADDERS, None);
    assert_eq!(ladders.stop(), "refusal_free", "{name}: {:?}", ladders.summary);
    assert!(ladders.patch.contains("using ::acme::S;"), "{name}: {}", ladders.patch);
    assert!(!ladders.patch.contains("acme::S(\"123\")"), "{name}: {}", ladders.patch);
    assert_eq!(ladders.code, value, "{name}");
}

/// A changed string would change the value from 24 to 22.
#[test]
fn wp526_engine_refuses_a_string_whose_bound_is_read() {
    let _back_out = back_out::back_out();
    let array = "template <unsigned long N> int rep(const char (&)[N], int) { return N; }
#define ONE(x) rep(#x, x)";
    keeps_the_string("array", array, 24);
    keeps_the_string("sizeof", "#define ONE(x) (0 * (x) + int(sizeof(#x)))", 24);
}

/// Right images that the engine rejects: the value is 49 with either text.
#[test]
fn wp526_engine_limit_more_forms_than_the_conditional_are_rejected() {
    let _back_out = back_out::back_out();
    for (name, prelude) in [
        (
            "function-template",
            "template <class V> int rep(const char *, V x) { return x; }
#define ONE(x) rep(#x, x)",
        ),
        (
            "class-parameter",
            "struct V { const char *p; V(const char *q) : p(q) {} };
int rep(V, int x) { return x; }
#define ONE(x) rep(#x, x)",
        ),
        (
            "stream",
            "struct O { int n = 0; O &operator<<(const char *) { return *this; }
O &operator<<(int v) { n = v; return *this; } };
#define ONE(x) (O() << (x) << #x).n",
        ),
        (
            "losing-overload",
            "int rep(const char *, int x) { return x; }
struct No {}; template <unsigned long N> int rep(const char (&)[N], No) { return N; }
#define ONE(x) rep(#x, x)",
        ),
        (
            "conditional",
            "int rep(const char *, int x) { return x; }
#define ONE(x) rep((x) ? \"\" : #x, x)",
        ),
    ] {
        keeps_the_string(name, prelude, 49);
    }
}

/// A constant expression counts the characters of the string.
const COUNTED: &str = r#"extern "C" int printf(const char *, ...);
namespace legacy { struct S { const char *p; S(const char *q) : p(q) {} }; }
template <class HE> int hw(legacy::S s) { return s.p[0]; }
constexpr int len(const char *s) { int n = 0; while (*s++) ++n; return n; }
#define ONE(x) enum { E = len(#x) }; return E * 1000 + (x)
template <class T> struct P { int run() { ONE(hw<T>(legacy::S("123"))); } };
int main() { printf("%d", P<int>().run()); }
"#;

/// What the program `main` prints when `compiler` builds it.
fn prints(root: &Path, mut compiler: Command, main: &Path, standard: &str) -> String {
    let program = root.join("prog");
    let out = compiler.arg(format!("-std={standard}")).arg(main).arg("-o").arg(&program).output();
    let out = out.unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(proc::built(&program).output().unwrap().stdout).unwrap()
}

/// No mode publishes the image, which prints 21049 for 23049: the changed
/// constant is a `derived_changed` row. The ordinary run published it before
/// WP-609.
#[test]
fn wp526_engine_refuses_a_string_that_a_constant_counts() {
    let _back_out = back_out::back_out();
    let gcc = gcc("a string that a constant counts");
    for standard in ["c++17", "c++20", "c++23"] {
        for mode in [JUDGED, LADDERS, &[]] {
            let tag = format!("wp526-counted-{standard}{}", mode.concat());
            let root = test_root(&tag);
            let summary = run_with_standard(&root, "40", COUNTED, "", &[], mode, standard);
            let stop = get_str(&summary, "stop_reason");
            assert_eq!(stop, Some("base_verified"), "{tag}: {summary:?}");
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            assert!(patch.is_empty(), "{tag}: {patch}");
            if mode == JUDGED {
                let stay = "finding: DerivedChanged: all of m.cpp: legacy::S";
                assert_eq!(causes(&root, &summary), [stay], "{tag}");
            }
            if !mode.is_empty() {
                continue;
            }
            let moved = root.join("moved.cpp");
            fs::write(&moved, COUNTED.replace("legacy", "acme")).unwrap();
            for (main, printed) in [(root.join("src/m.cpp"), "23049"), (moved, "21049")] {
                let clang = oracle::oracle().link();
                assert_eq!(prints(&root, clang, &main, standard), printed, "{tag}");
                if let Some(gcc) = &gcc {
                    let gcc = with_linker(gcc);
                    assert_eq!(prints(&root, gcc, &main, standard), printed, "{tag}");
                }
            }
        }
    }
}
