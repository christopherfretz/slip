//! WP-442, a nested stub must preserve retained written namespace qualifiers.

use super::wp361_dir_residue::{round_sites, wp361_run_soft};
use super::*;

const YAML: &str = "#pragma once
namespace legacy::yaml {
struct Node {};
void dumpTokens();
template<class T> struct Traits;
}
";

const IMPORTS: &str = "#include \"dep/yaml.h\"
namespace legacy { struct Moved {}; }
using namespace legacy;
using namespace yaml;
Moved *moved;
Node *old;
";

const LATER: &str = "namespace legacy::yaml { int late_mover() { return 7; } }\n";
const GUARDED: &str = "namespace acme { namespace yaml { } } using namespace ::acme::yaml;";

#[test]
fn wp442_omits_only_the_empty_nested_pair_at_retained_heads() {
    for (tag, head) in [
        ("yaml-parser", "void yaml::dumpTokens() {}"),
        ("global", "void ::yaml::dumpTokens() {}"),
        ("specialization", "template<> struct yaml::Traits<int> { int v; };"),
        ("friend", "struct Holder { friend struct yaml::Node; };"),
        ("alias", "namespace Y = yaml; Y::Node *alias_node;"),
    ] {
        let a = format!("{IMPORTS}{head}\n");
        let (patch, report) = wp343_run(
            tag,
            &[("dep/yaml.h", YAML), ("a.cpp", &a), ("b.cpp", LATER)],
            &["a.cpp", "b.cpp"],
        );
        assert!(patch.contains("using namespace ::acme;"), "{tag}\n{patch}");
        assert!(patch.contains("using namespace ::legacy::yaml;"), "{tag}\n{patch}");
        assert!(!patch.contains(GUARDED), "{tag}\n{patch}");
        assert!(patch.contains("+namespace acme::yaml { int late_mover()"), "{tag}\n{patch}");
        wp343_verified(tag, &report, &patch);
    }
}

#[test]
fn wp442_keeps_pairs_when_p0_moves_the_head_or_lookup_stops_in_the_old_scope() {
    for (tag, head) in [
        ("old-scope", "namespace legacy { void yaml::dumpTokens() {} }\n"),
        (
            "moved-head",
            "namespace legacy::yaml { int late_mover(); }\n                        int yaml::late_mover() { return 7; }\nint use = late_mover();\n",
        ),
    ] {
        let a = format!("{IMPORTS}{head}");
        let mut files = vec![("dep/yaml.h", YAML), ("a.cpp", a.as_str())];
        let mut tus = vec!["a.cpp"];
        if tag == "old-scope" {
            files.push(("b.cpp", LATER));
            tus.push("b.cpp");
        }
        let (patch, report, summary, clang) = wp361_run_soft(tag, &files, &tus, &[]);
        assert!(clang.is_empty(), "{tag}: {clang:?}\n{patch}");
        assert_eq!(round_sites(&summary, 1, "directive_visibility_unknown"), 0, "{patch}");
        assert!(patch.contains(GUARDED), "{tag}\n{patch}");
        wp343_verified(tag, &report, &patch);
    }
}

#[test]
fn wp442_keeps_a_needed_guard_for_a_later_mover_in_this_reader() {
    let a = format!("{IMPORTS}void ::yaml::dumpTokens() {{}}\n{LATER}int use = late_mover();\n");
    let (patch, report, summary, clang) =
        wp361_run_soft("nonempty", &[("dep/yaml.h", YAML), ("a.cpp", &a)], &["a.cpp"], &[]);
    assert!(clang.is_empty(), "{clang:?}\n{patch}");
    assert_eq!(round_sites(&summary, 1, "directive_visibility_unknown"), 0, "{patch}");
    assert!(patch.contains(GUARDED), "{patch}");
    assert!(patch.contains("+void ::legacy::yaml::dumpTokens()"), "{patch}");
    assert!(patch.contains("+namespace acme::yaml { int late_mover()"), "{patch}");
    wp343_verified("nonempty", &report, &patch);
}

#[test]
fn wp442_one_shared_reader_cannot_omit_a_guard_needed_by_another() {
    let a = "#include \"imports.h\"\nvoid yaml::dumpTokens() {}\n";
    let b = format!("#include \"imports.h\"\n{LATER}int use = late_mover();\n");
    let (patch, report, summary, clang) = wp361_run_soft(
        "shared-mixed",
        &[("dep/yaml.h", YAML), ("imports.h", IMPORTS), ("a.cpp", a), ("b.cpp", &b)],
        &["a.cpp", "b.cpp"],
        &[],
    );
    assert!(clang.is_empty(), "{clang:?}\n{patch}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(!patch.contains(GUARDED), "{patch}");
    wp343_verified("shared-mixed", &report, &patch);
}
