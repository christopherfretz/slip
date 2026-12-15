//! Moving namespace declarators in a split (spec/landed/migrate/WP-454.md).
use super::*;

fn check(tag: &str, source: &str, policy: &str, owner: &str, held: &str, extra: &str) {
    let (summary, posts, _, report) =
        wp387_head_sites::run_and_verify(tag, &[("main.cpp", source)], policy);
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{tag}: {summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{tag}: {summary:?}");
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{tag}: {report:?}\n{posts:#?}");

    // Ask Clang to link a fresh caller against the two intended owners.
    let root = test_root(tag);
    let main = root.join("call.cpp");
    let caller =
        format!("int main() {{ return {owner}::f() + {held}::held() + {extra}::extra() - 3; }}\n");
    fs::write(&main, format!("{}\n{caller}", posts[0])).unwrap();
    assert_eq!(clang_runs_fixture(&main, &root.join("post"), None), 0, "{tag}: {posts:#?}");
}

const SPLIT: &str = "namespace legacy {
namespace detail {
int held() { return 1; }
int f();
int extra() { return 2; }
}
}
";
const HOLD: &str = "stay legacy::detail::held\n";

#[test]
fn wp454_relative_declarator_uses_the_split_owner() {
    for (tag, import, qualifier) in [
        ("wp454-tu", "using namespace legacy;", "detail"),
        ("wp454-full", "using namespace legacy;", "legacy::detail"),
    ] {
        check(
            tag,
            &format!("{SPLIT}{import}\nint {qualifier}::f() {{ return 0; }}\n"),
            HOLD,
            "acme::detail",
            "legacy::detail",
            "acme::detail",
        );
    }
}

#[test]
fn wp454_staying_target_keeps_the_original_owner() {
    check(
        "wp454-stay",
        &format!("{SPLIT}using namespace legacy;\nint detail::f() {{ return 0; }}\n"),
        &format!("{HOLD}stay legacy::detail::f\n"),
        "legacy::detail",
        "legacy::detail",
        "acme::detail",
    );
}

#[test]
fn wp454_moves_a_class_member_using_the_class_owner() {
    check(
        "wp454-member",
        &format!(
            "{}using namespace legacy;\nint detail::C::f() {{ return 0; }}\n",
            SPLIT.replace("int f();", "struct C { static int f(); };")
        ),
        HOLD,
        "acme::detail::C",
        "legacy::detail",
        "acme::detail",
    );
}

#[test]
fn wp454_moves_an_alias_with_its_whole_target() {
    check(
        "wp454-alias",
        "namespace legacy {
int held() { return 1; }
namespace detail {
int f();
int extra() { return 2; }
}
namespace D = detail;
}
using namespace legacy;
int D::f() { return 0; }
",
        "stay legacy::held\n",
        "acme::detail",
        "legacy",
        "acme::detail",
    );
}

#[test]
fn wp454_namespace_scope_import_through_an_unchanged_header() {
    let source = format!(
        "{SPLIT}#include \"dep/bridge.h\"\nusing namespace bridge;\nint detail::f() {{ return 0; }}\n"
    );
    let (patch, report, summary) = wp343_with_policy(
        "wp454-bridge",
        &[
            ("main.cpp", &source),
            ("dep/bridge.h", "namespace bridge { using namespace legacy; }\n"),
        ],
        &["main.cpp"],
        true,
        None,
        Some(HOLD),
    );
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    assert!(patch.contains("+int acme::detail::f()"), "{patch}");
    wp343_verified("wp454-bridge", &report, &patch);
}

#[test]
fn wp454_verify_rejects_incomplete_nominations() {
    // A legal declarator edit cannot certify a different namespace alias
    // or using-directive that has lost half of its original nomination.
    for (tag, source, policy, expected, pins) in [
        (
            "wp454-split-alias",
            format!("{SPLIT}namespace D = legacy::detail;\nint D::f() {{ return 0; }}\n"),
            HOLD,
            "D",
            1,
        ),
        (
            // Without the pin all of detail would disappear from legacy
            // and the unchanged alias declaration would fail to compile.
            "wp454-last-alias-target",
            "namespace legacy {
int held() { return 1; }
namespace detail {
int f();
int extra() { return 2; }
}
}
namespace D = legacy::detail;
int D::f() { return 0; }
"
            .to_owned(),
            "stay legacy::held\n",
            "D",
            1,
        ),
        (
            "wp454-split-import",
            format!(
                "{SPLIT}namespace bridge {{ using namespace legacy; }}\nusing namespace bridge;\nint detail::f() {{ return 0; }}\n"
            ),
            HOLD,
            "bridge::<using_directive legacy>",
            0,
        ),
    ] {
        let (patch, report, summary) = wp343_with_policy(
            tag,
            &[("main.cpp", &source)],
            &["main.cpp"],
            true,
            None,
            Some(policy),
        );
        assert_eq!(get_u64(&summary, "pins_added"), Some(pins), "{tag}: {patch}");
        assert_eq!(get_str(&report, "verdict"), Some("not_verified"), "{tag}: {patch}");
        let groups = get_field(get_field(&report, "findings").unwrap(), "groups")
            .and_then(Value::as_array)
            .unwrap();
        assert!(groups.iter().any(|g| get_str(g, "name") == Some(expected)), "{tag}: {report:?}");
    }
}

#[test]
fn wp454_explicit_inline_qualifier_survives_the_split() {
    check(
        "wp454-inline",
        "namespace legacy {
int held() { return 1; }
inline namespace v1 {
namespace detail {
int f();
int extra() { return 2; }
}
}
}
using namespace legacy;
int v1::detail::f() { return 0; }
",
        "stay legacy::held\n",
        "acme::v1::detail",
        "legacy",
        "acme::v1::detail",
    );
}
