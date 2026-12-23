//! WP-625 (`spec/landed/migrate/WP-625.md`, "Not with C linkage"): a run that no longer
//! stops moves the rest of its program too. A function with C linkage that a read-only
//! file declares stays with that declaration (`spec/landed/verify/WP-622.md`).
use std::collections::BTreeSet;

use super::wp625_single_sites::{LADDERS, ORDINARY, OTHER, OTHER_MOVED, ran, stale};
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

/// `b.cpp` defines the read-only `hv`, and `o` there calls it in a constant expression.
/// Had the definition moved, GCC would take the other `pick`: `o()` is 2 for 1. It stays,
/// and everything the stop held back moves. In the last two nothing was ever stopped.
#[test]
fn wp625_a_run_that_no_longer_stops_keeps_a_c_linkage_definition() {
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
    let q = "namespace acme { template <int N> struct Q { enum class E { ea = 4 }; }; }";
    let using_enum = "namespace legacy { using enum ::acme::Q<DEPK()>::E; }";
    let f_moved = "namespace acme { inline int f(int) { return 5; } }";
    let joined = format!("{f_moved}  namespace legacy {{ using ::acme::f; }} ");
    let joined = [joined.as_str()];
    let enum_stays = [q, using_enum];
    let f_called = [f_moved, "int use() { return acme::f(1); }"];
    let enum_moved = [q, "namespace acme { using enum Q<4>::E; }"];
    // The lines that change beside `other`, with ladders in the second place.
    let forms: [(&str, &str, String, i32, [&[&str]; 2]); 11] = [
        ("alias-root-overload", &root, format!("{over}\n{alias} {call_over}"), 71, [&[], &[]]),
        (
            "alias-root-use",
            &root,
            format!("{alias} {{ return int(sizeof(m::hv(1))); }}"),
            41,
            [&[], &[]],
        ),
        (
            "alias-root-other",
            &root,
            format!("namespace legacy {g}\n{alias} {{ return m::g(); }}"),
            51,
            [&[], &[]],
        ),
        (
            "alias-nested-overload",
            &nested,
            format!("{over_in}\n{alias} {call_over}"),
            71,
            [&[], &[]],
        ),
        (
            "alias-nested-other",
            &nested,
            format!("namespace legacy::in {g}\n{alias} {{ return m::g(); }}"),
            51,
            [&[], &[]],
        ),
        ("using", &using, format!("{f} {{ return legacy::/*c*/f(1); }}"), 51, [&[], &joined]),
        ("friend", &held, format!("{friend}\n{unused}"), 1, [&[], &[]]),
        (
            "static-assert",
            &held,
            format!("namespace legacy {{ static_assert(DEPK() == 4); }}\n{unused}"),
            1,
            [&[], &[]],
        ),
        (
            "using-enum",
            &held,
            format!("{e}namespace legacy {{ using enum Q<DEPK()>::E; }}\n{unused}"),
            1,
            [&enum_stays, &[]],
        ),
        ("using-control", &using, format!("{f} {{ return legacy::f(1); }}"), 51, [&f_called; 2]),
        (
            "using-enum-control",
            &held,
            format!("{e}namespace legacy {{ using enum Q<4>::E; }}\n{unused}"),
            1,
            [&enum_moved; 2],
        ),
    ];
    for (form, dep, text, result, lines) in &forms {
        let dep = format!("#pragma once\n{dep}");
        let main = format!(
            "#include \"dep/dep.h\"\n{text}\nint o();\nint main() {{ return use() * 10 + o(); }}\n"
        );
        let space = if form.contains("nested") { "legacy::in" } else { "legacy" };
        let b = format!(
            "#include \"dep/dep.h\"\n\
             namespace {space} {{ extern \"C\" constexpr int hv(int a) {{ return a; }} }}\n{PICK}{OTHER}"
        );
        let files = [("dep/dep.h", dep.as_str()), ("m.cpp", &main), ("b.cpp", &b)];
        for ((mode, options), lines) in
            [("ordinary", ORDINARY), ("ladders", LADDERS)].iter().zip(lines)
        {
            for standard in ["c++20", "c++23"] {
                let tag = format!("c-linkage-{form}-{mode}-{standard}");
                let ran = ran(&tag, (options, standard), &files, "", *result);
                let mut all = vec![OTHER_MOVED];
                all.extend(*lines);
                assert_eq!(ran.added(), all, "{tag}: {:?}", ran.summary);
                // With ladders these two are right and `not_verified`, by the names they keep.
                if *mode == "ladders" && ["static-assert", "using-enum"].contains(form) {
                    let kept = BTreeSet::from_iter(stale(&ran.report));
                    let names: &[&str] = if *form == "using-enum" {
                        &["legacy::E", "legacy::ea"]
                    } else {
                        &["legacy::(unnamed)"]
                    };
                    assert!(kept.iter().eq(names), "{tag}: {kept:?}");
                } else {
                    wp343_verified(&tag, &ran.report, &ran.patch);
                }
            }
        }
    }
}
