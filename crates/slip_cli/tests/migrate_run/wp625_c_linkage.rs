//! WP-625 (`spec/landed/migrate/WP-625.md`, "Limits"): a run that no longer stops moves
//! the rest of its program too, also a function with C linkage that a read-only file
//! declares. GCC gives another value then, in the same program without the lifted stop as
//! well. The images here are known to be wrong until WP-622.
use super::wp625_single_sites::{ORDINARY, ran_wrong};
use super::*;

const HV: &str = "namespace legacy { extern \"C\" constexpr int hv(int); }\n\
     namespace legacy { template <class T> constexpr int look(T t) { return hv(t); } }\n";
const HV_IN: &str = "namespace legacy::in { extern \"C\" constexpr int hv(int); }\n\
     namespace legacy { template <class T> constexpr int look(T t) { return in::hv(t); } }\n";
/// `hv` of a read-only file, defined here, decides the overload `o` calls.
const PICK: &str = "template <class T, int V = legacy::look(T{3})> int pick(int) { return 1; }\n\
     template <class T> int pick(...) { return 2; }\n\
     int o() { return pick<int>(0); }\n";
const HELD: &str = "namespace legacy { struct B { static constexpr int k() { return 4; } }; }\n\
     #define DEPK() B::k()\n";

/// Each program is published and `verified`, right with Clang (`o()` is 1) and wrong with
/// GCC (`o()` is 2). In the last two nothing was ever stopped, and the image is the same.
/// Once WP-622 keeps the definition with its declaration, each publishes nothing or an
/// image with the first value.
#[test]
fn wp625_expected_wrong_c_linkage_moves_where_the_run_no_longer_stops() {
    let root = format!("{HV}namespace legacy {{ namespace n = ::legacy; }}\n");
    let nested = format!("{HV_IN}namespace legacy {{ namespace n = in; }}\n");
    let using = format!(
        "{HV}namespace other {{ inline int f(long) {{ return 1; }} }}\n\
         namespace legacy {{ using other::f; }}\n"
    );
    let held = format!("{HV}{HELD}");
    let over = "namespace legacy { inline int hv(const char*) { return 3; } }";
    let over_in = "namespace legacy::in { inline int hv(const char*) { return 3; } }";
    let alias = "namespace m = legacy::n;\nint use()";
    let call_over = "{ return m::hv(\"a\") + int(sizeof(m::hv(1))); }";
    let g = "{ inline int g() { return 5; } }";
    let friend = "struct Gl {};\nnamespace legacy { struct F { friend Gl; int a = DEPK(); }; }";
    let e = "namespace legacy { template <int N> struct Q { enum class E { ea = 4 }; }; }\n";
    let unused = "int use() { return 0; }";
    let f = "namespace legacy { inline int f(int) { return 5; } }\nint use()";
    let forms: [(&str, &str, String, i32); 11] = [
        ("alias-root-overload", &root, format!("{over}\n{alias} {call_over}"), 71),
        ("alias-root-use", &root, format!("{alias} {{ return int(sizeof(m::hv(1))); }}"), 41),
        (
            "alias-root-other",
            &root,
            format!("namespace legacy {g}\n{alias} {{ return m::g(); }}"),
            51,
        ),
        ("alias-nested-overload", &nested, format!("{over_in}\n{alias} {call_over}"), 71),
        (
            "alias-nested-other",
            &nested,
            format!("namespace legacy::in {g}\n{alias} {{ return m::g(); }}"),
            51,
        ),
        ("using", &using, format!("{f} {{ return legacy::/*c*/f(1); }}"), 51),
        ("friend", &held, format!("{friend}\n{unused}"), 1),
        (
            "static-assert",
            &held,
            format!("namespace legacy {{ static_assert(DEPK() == 4); }}\n{unused}"),
            1,
        ),
        (
            "using-enum",
            &held,
            format!("{e}namespace legacy {{ using enum Q<DEPK()>::E; }}\n{unused}"),
            1,
        ),
        ("using-control", &using, format!("{f} {{ return legacy::f(1); }}"), 51),
        (
            "using-enum-control",
            &held,
            format!("{e}namespace legacy {{ using enum Q<4>::E; }}\n{unused}"),
            1,
        ),
    ];
    for (form, dep, text, result) in &forms {
        let dep = format!("#pragma once\n{dep}");
        let main = format!(
            "#include \"dep/dep.h\"\n{text}\nint o();\nint main() {{ return use() * 10 + o(); }}\n"
        );
        let space = if form.contains("nested") { "legacy::in" } else { "legacy" };
        let b = format!(
            "#include \"dep/dep.h\"\n\
             namespace {space} {{ extern \"C\" constexpr int hv(int a) {{ return a; }} }}\n{PICK}"
        );
        let files = [("dep/dep.h", dep.as_str()), ("m.cpp", &main), ("b.cpp", &b)];
        for standard in ["c++20", "c++23"] {
            let tag = format!("c-linkage-{form}-{standard}");
            let after = [*result, result + 1];
            let ran = ran_wrong(&tag, (ORDINARY, standard), &files, *result, after);
            wp343_verified(&tag, &ran.report, &ran.patch);
        }
    }
}
