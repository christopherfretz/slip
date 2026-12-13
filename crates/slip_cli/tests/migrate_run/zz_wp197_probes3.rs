//! Review probes (round 2): the declarator-head guard's width and its edges.
use super::wp361_dir_residue::{pin_none_sites, round_sites, wp361_run_soft};
use super::{get_str, get_u64};

const RETAINED: &str = "#pragma once\n\
    namespace legacy::yaml { struct Node { void method(); }; void retained(); \
    template <class T> struct Traits; }\n";

const IMPORTS: &str = "#include \"dep/yaml.h\"\nnamespace legacy { struct Moved {}; }\n\
                       using namespace legacy;\nusing namespace yaml;\nMoved *moved;\nNode *old;\n";

const LATE_OPENING: &str = "namespace legacy::yaml { int late_mover() { return 7; } }\n";

/// (clang ok, plan complete+refusal_free, round-1 refusals, verify verdict)
fn outcome(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (bool, bool, u64, Option<String>) {
    let (patch, verify, summary, clang) = wp361_run_soft(tag, files, tus, &[]);
    let refused = round_sites(&summary, 1, "directive_visibility_unknown");
    let verdict = get_str(&verify, "verdict").map(str::to_owned);
    let state = get_str(&summary, "plan_state").map(str::to_owned);
    let stop = get_str(&summary, "stop_reason").map(str::to_owned);
    let rounds = get_u64(&summary, "rounds_run");
    let pin_none = pin_none_sites(&summary);
    eprintln!(
        "PROBE {tag}: state={state:?} stop={stop:?} rounds={rounds:?} refused_r1={refused} \
         pin_none={pin_none} verify={verdict:?} clang_fail={}",
        clang.len()
    );
    eprintln!("PROBE {tag}: clang={clang:?}");
    eprintln!("PROBE {tag}: patch=\n{patch}");
    let complete = state.as_deref() == Some("complete") && stop.as_deref() == Some("refusal_free");
    assert_eq!(pin_none, 0, "{tag}: pin_none");
    (clang.is_empty(), complete, refused, verdict)
}

/// A declarator head inside the old namespace binds there first: the stub cannot
/// make it ambiguous, so no refusal is needed (base: stub written, compiles).
#[test]
fn zz_r2_redecl_head_inside_old_namespace() {
    let tag = "zz-r2-inside";
    let (clang, complete, refused, verdict) = outcome(
        tag,
        &[
            ("dep/yaml.h", RETAINED),
            ("a.cpp", &format!("{IMPORTS}namespace legacy {{ void yaml::retained() {{}} }}\n")),
            ("b.cpp", LATE_OPENING),
        ],
        &["a.cpp", "b.cpp"],
    );
    assert!(clang && complete, "{tag}");
    assert_ne!(verdict.as_deref(), Some("not_verified"), "{tag}");
    assert_eq!(refused, 0, "{tag}: a head bound inside the old namespace refused the pair");
}

/// A globally qualified declarator head `::yaml::` also reaches the root import
/// (qualified lookup in :: follows its using-directives).
#[test]
fn zz_r2_global_qualified_redecl_head() {
    let tag = "zz-r2-global";
    let (clang, complete, refused, verdict) = outcome(
        tag,
        &[
            ("dep/yaml.h", RETAINED),
            ("a.cpp", &format!("{IMPORTS}void ::yaml::retained() {{}}\n")),
            ("b.cpp", LATE_OPENING),
        ],
        &["a.cpp", "b.cpp"],
    );
    eprintln!("PROBE {tag}: refused={refused} verdict={verdict:?}");
    assert!(!(verdict.as_deref() == Some("verified") && !clang), "{tag}: WRONG (verify ok, clang rejects)");
    assert!(clang && complete, "{tag}");
}

/// An explicit specialization written through the nested name.
#[test]
fn zz_r2_explicit_specialization_head() {
    let tag = "zz-r2-spec";
    let (clang, complete, refused, verdict) = outcome(
        tag,
        &[
            ("dep/yaml.h", RETAINED),
            ("a.cpp", &format!("{IMPORTS}template <> struct yaml::Traits<int> {{ int v; }};\n")),
            ("b.cpp", LATE_OPENING),
        ],
        &["a.cpp", "b.cpp"],
    );
    eprintln!("PROBE {tag}: refused={refused} verdict={verdict:?}");
    assert!(!(verdict.as_deref() == Some("verified") && !clang), "{tag}: WRONG (verify ok, clang rejects)");
    assert!(clang && complete, "{tag}");
}

/// A declarator head written by a macro expansion.
#[test]
fn zz_r2_macro_redecl_head() {
    let tag = "zz-r2-macro";
    let (clang, complete, refused, verdict) = outcome(
        tag,
        &[
            ("dep/yaml.h", RETAINED),
            ("a.cpp", &format!("{IMPORTS}#define DEFINE(n) void yaml::n() {{}}\nDEFINE(retained)\n")),
            ("b.cpp", LATE_OPENING),
        ],
        &["a.cpp", "b.cpp"],
    );
    eprintln!("PROBE {tag}: refused={refused} verdict={verdict:?}");
    assert!(!(verdict.as_deref() == Some("verified") && !clang), "{tag}: WRONG (verify ok, clang rejects)");
    assert!(clang && complete, "{tag}");
}

/// A friend declaration naming a retained class through the nested name.
#[test]
fn zz_r2_friend_head() {
    let tag = "zz-r2-friend";
    let (clang, complete, refused, verdict) = outcome(
        tag,
        &[
            ("dep/yaml.h", RETAINED),
            ("a.cpp", &format!("{IMPORTS}struct Holder {{ friend struct yaml::Node; }};\n")),
            ("b.cpp", LATE_OPENING),
        ],
        &["a.cpp", "b.cpp"],
    );
    eprintln!("PROBE {tag}: refused={refused} verdict={verdict:?}");
    assert!(!(verdict.as_deref() == Some("verified") && !clang), "{tag}: WRONG (verify ok, clang rejects)");
    assert!(clang && complete, "{tag}");
}

/// The YAMLParser shape with the declarator head in a second, unrelated TU only:
/// the guard is per reading unit.
#[test]
fn zz_r2_head_in_unit_without_the_pair() {
    let tag = "zz-r2-other-unit";
    let (clang, complete, refused, verdict) = outcome(
        tag,
        &[
            ("dep/yaml.h", RETAINED),
            ("a.cpp", IMPORTS),
            ("b.cpp", &format!("#include \"dep/yaml.h\"\nvoid legacy::yaml::retained() {{}}\n{LATE_OPENING}")),
        ],
        &["a.cpp", "b.cpp"],
    );
    eprintln!("PROBE {tag}: refused={refused} verdict={verdict:?}");
    assert!(clang && complete, "{tag}");
}

/// SlowDynamicAPInt.cpp shape: a declarator head `yaml::late_mover` whose entity
/// moves. P0 writes such a head toward its entity, so the stub cannot leave it
/// ambiguous; base keeps the guarded pair, compiles and verifies.
#[test]
fn zz_r2_redecl_head_of_a_mover() {
    let tag = "zz-r2-mover-head";
    let (clang, complete, refused, verdict) = outcome(
        tag,
        &[
            ("dep/yaml.h", RETAINED),
            (
                "a.cpp",
                &format!(
                    "{IMPORTS}namespace legacy::yaml {{ int late_mover(); }}\n\
                     int yaml::late_mover() {{ return 7; }}\nint r = late_mover();\n"
                ),
            ),
        ],
        &["a.cpp"],
    );
    assert!(clang && complete, "{tag}");
    assert_ne!(verdict.as_deref(), Some("not_verified"), "{tag}");
    assert_eq!(refused, 0, "{tag}: a moving entity's declarator head refused the pair");
}

/// Same, with the mover declared in a later owned header and defined in a.cpp.
#[test]
fn zz_r2_redecl_head_of_a_header_mover() {
    let tag = "zz-r2-mover-head-hdr";
    let (clang, complete, refused, verdict) = outcome(
        tag,
        &[
            ("dep/yaml.h", RETAINED),
            ("late.h", "#pragma once\nnamespace legacy::yaml { int late_mover(); }\n"),
            (
                "a.cpp",
                &format!(
                    "{IMPORTS}#include \"late.h\"\nint yaml::late_mover() {{ return 7; }}\n\
                     int r = late_mover();\n"
                ),
            ),
        ],
        &["a.cpp"],
    );
    assert!(clang && complete, "{tag}");
    assert_ne!(verdict.as_deref(), Some("not_verified"), "{tag}");
    assert_eq!(refused, 0, "{tag}: a moving entity's declarator head refused the pair");
}
