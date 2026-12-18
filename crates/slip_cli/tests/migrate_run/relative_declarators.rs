//! Relatively qualified out-of-line declarators of moving entities in a
//! split namespace (`spec/migrate.md` §11.5).
//!
//! The written prefix (`detail::` reached through a using-directive, an
//! alias or a written inline namespace) is never resolved by Slip: the
//! split session asks Kiln for the projected owner of the declarator and
//! for the certified spelling at its exact site. Every case runs
//! `slip migrate run`, then `slip verify --overlay` on the image, and Clang
//! links a fresh caller against the owners each function must have.
use super::*;

/// One translation unit, the `held` stayer and the `extra` mover around the
/// declarator under test. `owner`, `held` and `extra` are the namespaces a
/// fresh caller names each function by after the move.
fn moves_in_one_round(tag: &str, source: &str, policy: &str, owners: [&str; 3]) -> String {
    let (summary, posts, _, report) =
        wp387_head_sites::run_and_verify(tag, &[("main.cpp", source)], policy);
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{tag}: {summary:?}\n{posts:#?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{tag}: {summary:?}\n{posts:#?}");
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{tag}: {report:?}\n{posts:#?}");
    let [owner, held, extra] = owners;
    links_against(tag, &posts[0], &format!("{owner}::f() + {held}::held() + {extra}::extra() - 3"));
    posts[0].clone()
}

/// Clang compiles the image with a fresh `main` and runs it to 0.
fn links_against(tag: &str, post: &str, sum: &str) {
    let root = test_root(&format!("{tag}-caller"));
    let main = root.join("call.cpp");
    fs::write(&main, format!("{post}\nint main() {{ return {sum}; }}\n")).unwrap();
    assert_eq!(clang_runs_fixture(&main, &root.join("post"), None), 0, "{tag}: {post}");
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
const MOVED: [&str; 3] = ["acme::detail", "legacy::detail", "acme::detail"];

/// The package's repro: `detail::` names `legacy::detail` only through the
/// TU-scope directive. Round 1 moves `f` with `extra`; the fully qualified
/// spelling is the control.
#[test]
fn relative_declarator_through_a_tu_directive_moves_in_one_round() {
    for (tag, qualifier, spelled) in [
        ("rel-tu", "detail", "int ::acme::detail::f()"),
        ("rel-full", "legacy::detail", "int acme::detail::f()"),
    ] {
        let post = moves_in_one_round(
            tag,
            &format!("{SPLIT}using namespace legacy;\nint {qualifier}::f() {{ return 0; }}\n"),
            HOLD,
            MOVED,
        );
        assert!(post.contains(spelled), "{tag}: {post}");
    }
}

/// The directive that reaches `legacy` is written in a namespace of a
/// read-only header, and that namespace is nominated at TU scope. The plan
/// cannot pair the header's directive, so Kiln certifies the unrooted
/// spelling of the projected owner at the declarator.
#[test]
fn relative_declarator_through_a_namespace_scope_directive_moves_in_one_round() {
    let source = format!(
        "#include \"dep/bridge.h\"\n{SPLIT}using namespace bridge;\nint detail::f() {{ return 0; }}\nint main() {{ return legacy::detail::f() + legacy::detail::held() + legacy::detail::extra() - 3; }}\n"
    );
    let (patch, report, summary) = split_moving_declarators::run_with_policy_and_verify(
        "rel-ns-scope-readonly",
        &[
            ("main.cpp", &source),
            (
                "dep/bridge.h",
                "#pragma once\nnamespace legacy {}\nnamespace bridge { using namespace legacy; }\n",
            ),
        ],
        &["main.cpp"],
        HOLD,
    );
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    assert!(patch.contains("acme::detail::f()"), "{patch}");
    wp343_verified("rel-ns-scope-readonly", &report, &patch);
}

/// The prefix is an alias. When the alias is declared in the split
/// namespace and names the whole moving `detail`, it moves with its target
/// and the declarator keeps naming it.
#[test]
fn relative_declarator_through_a_moving_alias_moves_in_one_round() {
    moves_in_one_round(
        "rel-alias-moves",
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
        ["acme::detail", "legacy", "acme::detail"],
    );
}

/// Review attack (c)/(d): the prefix reaches the split namespace through an
/// owned alias or an owned namespace-scope directive that keeps naming
/// `legacy::detail` only. The declarator itself is respelled to its
/// projected owner, but the alias or directive loses the moved part of its
/// nomination, and Verify reports exactly that name: the image is never
/// `verified` (WP-343 known limit for the directive).
#[test]
fn relative_declarator_through_a_split_alias_or_directive_is_never_verified() {
    for (tag, source, finding) in [
        (
            "rel-alias-split",
            format!("{SPLIT}namespace ld = legacy::detail;\nint ld::f() {{ return 0; }}\n"),
            "ld",
        ),
        (
            "rel-ns-scope-owned",
            format!(
                "{SPLIT}namespace bridge {{ using namespace legacy; }}\nusing namespace bridge;\nint detail::f() {{ return 0; }}\n"
            ),
            "bridge::<using_directive legacy>",
        ),
    ] {
        let (summary, posts, _, report) =
            wp387_head_sites::run_and_verify(tag, &[("main.cpp", &source)], HOLD);
        assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{tag}: {summary:?}");
        assert!(posts[0].contains("int ::acme::detail::f()"), "{tag}: {posts:#?}");
        assert_eq!(get_str(&report, "verdict"), Some("not_verified"), "{tag}: {posts:#?}");
        let groups = get_field(get_field(&report, "findings").unwrap(), "groups")
            .and_then(Value::as_array)
            .unwrap();
        assert!(groups.iter().any(|g| get_str(g, "name") == Some(finding)), "{tag}: {report:?}");
    }
}

/// An inline namespace the declarator writes stays written: the projected
/// owner is `acme::detail::v1`, and the spelling still passes through `v1`.
/// The split sits outside the inline namespace, which W1 does not wrap.
#[test]
fn relative_declarator_through_a_written_inline_namespace_moves_in_one_round() {
    for (tag, source, policy, owners, spelled) in [
        (
            "rel-inline-outer",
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
            ["acme::v1::detail", "legacy", "acme::v1::detail"],
            "int v1::detail::f()",
        ),
        (
            "rel-inline-inner",
            "namespace legacy {
namespace detail {
int held() { return 1; }
inline namespace v1 {
int f();
}
int extra() { return 2; }
}
}
using namespace legacy;
int detail::v1::f() { return 0; }
",
            HOLD,
            ["acme::detail::v1", "legacy::detail", "acme::detail"],
            "::acme::detail::v1::f()",
        ),
    ] {
        let post = moves_in_one_round(tag, source, policy, owners);
        assert!(post.contains(spelled), "{tag}: {post}");
    }
}

/// The written prefix names a namespace whose members all stay, or the
/// declarator's own entity stays: the declarator keeps its `legacy` owner,
/// never moves, and the movers next to it still move in the same round.
#[test]
fn relative_declarator_naming_a_staying_namespace_keeps_its_owner() {
    let post = moves_in_one_round(
        "rel-stay-target",
        &format!("{SPLIT}using namespace legacy;\nint detail::f() {{ return 0; }}\n"),
        &format!("{HOLD}stay legacy::detail::f\n"),
        ["legacy::detail", "legacy::detail", "acme::detail"],
    );
    assert!(post.contains("int ::legacy::detail::f()"), "{post}");
    assert!(!post.contains("acme::detail::f"), "{post}");

    let (summary, posts, _, report) = wp387_head_sites::run_and_verify(
        "rel-stay-namespace",
        &[(
            "main.cpp",
            "namespace legacy {
namespace keep { int held(); int f(); }
namespace go { int g(); }
}
using namespace legacy;
int keep::held() { return 1; }
int keep::f() { return 0; }
int go::g() { return 2; }
",
        )],
        "stay legacy::keep::held\nstay legacy::keep::f\n",
    );
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{report:?}\n{posts:#?}");
    assert!(posts[0].contains("int ::legacy::keep::f()"), "{posts:#?}");
    assert!(posts[0].contains("int ::legacy::keep::held()"), "{posts:#?}");
    links_against(
        "rel-stay-namespace",
        &posts[0],
        "legacy::keep::f() + legacy::keep::held() + acme::go::g() - 3",
    );
}

/// The relative prefix names a namespace that is also opened in a
/// read-only header: the read-only part keeps the name in `legacy`, the
/// owned movers go to `acme`, and the declarator follows its own entity.
#[test]
fn relative_declarator_with_a_read_only_opening_of_its_namespace() {
    let source = "#include \"dep/ro.h\"
namespace legacy { namespace detail { int f(); int extra() { return 2; } } }
using namespace legacy;
int detail::f() { return 0; }
int main() { return legacy::detail::f() + legacy::detail::extra() + legacy::detail::ro() - 2; }
";
    let (patch, report, summary) = split_moving_declarators::run_with_policy_and_verify(
        "rel-readonly-opening",
        &[
            ("main.cpp", source),
            (
                "dep/ro.h",
                "#pragma once\nnamespace legacy { namespace detail { inline int ro() { return 0; } } }\n",
            ),
        ],
        &["main.cpp"],
        "",
    );
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    assert!(patch.contains("+int ::acme::detail::f()"), "{patch}");
    assert!(patch.contains("legacy::detail::ro()"), "{patch}");
    wp343_verified("rel-readonly-opening", &report, &patch);
}

/// A class member through the relative prefix: Kiln certifies the class's
/// projected namespace owner; the class name and member stay verbatim.
#[test]
fn relative_member_declarator_moves_in_one_round() {
    let post = moves_in_one_round(
        "rel-member",
        &format!(
            "{}using namespace legacy;\nint detail::C::f() {{ return 0; }}\n",
            SPLIT.replace("int f();", "struct C { static int f(); };")
        ),
        HOLD,
        ["acme::detail::C", "legacy::detail", "acme::detail"],
    );
    assert!(post.contains("acme::detail::C::f()"), "{post}");
}

/// Known limit (§11.5 R4): an inline namespace on the owner's path that the
/// declarator did not write is never written and never written past, so
/// `detail::f` for `legacy::detail::v1::f` refuses `inline_view` and its
/// entity is pinned. The final image is the unedited declaration in
/// `legacy`, verified.
#[test]
fn known_limit_unwritten_inline_namespace_pins_the_declarator() {
    let root = test_root("rel-inline-unwritten");
    let summary = wp438_judge::run_with_options(
        &root,
        "0",
        "namespace legacy {
namespace detail {
int held() { return 1; }
inline namespace v1 { int f(); }
int extra() { return 2; }
}
}
using namespace legacy;
int detail::f() { return 0; }
int main() { return detail::f() + detail::held() + detail::extra() - 3; }
",
        HOLD,
        &[],
        &[],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let rounds = get_field(&summary, "rounds").and_then(Value::as_array).unwrap();
    assert!(rounds.len() >= 2, "{summary:?}");
    assert!(
        get_u64(get_field(&rounds[0], "sites_by_reason").unwrap(), "inline_view")
            .is_some_and(|n| n >= 1),
        "{summary:?}"
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    assert!(!patch.contains("detail::f()"), "the declarator is never written:\n{patch}");
}

/// Known limit (Kiln request): Kiln's split-session declarator query
/// refuses a moving namespace function template's relative declarator
/// (`QualifierUnstable` for the unrooted form; the rooted form glues to the
/// `T` return type). The template is pinned in round 1 and stays in
/// `legacy`; its class-template neighbour still moves.
#[test]
fn known_limit_relative_function_template_declarator_is_pinned() {
    let (summary, posts, _, report) = wp387_head_sites::run_and_verify(
        "rel-fn-template",
        &[(
            "main.cpp",
            "namespace legacy {
namespace detail {
template <class T> struct Box { T get(); };
template <class T> T twice(T);
struct Stayer { int s(); };
}
}
using namespace legacy;
template <class T> T detail::Box<T>::get() { return T(); }
template <class T> T detail::twice(T x) { return x + x; }
int detail::Stayer::s() { return 0; }
int main() { detail::Box<int> b; detail::Stayer s; return b.get() + detail::twice(0) + s.s(); }
",
        )],
        "stay legacy::detail::Stayer\n",
    );
    let rounds = get_field(&summary, "rounds").and_then(Value::as_array).unwrap();
    assert_eq!(rounds.len(), 2, "{summary:?}");
    assert_eq!(
        get_u64(get_field(&rounds[0], "sites_by_reason").unwrap(), "declarator_placement_unknown"),
        Some(1),
        "{summary:?}"
    );
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{report:?}\n{posts:#?}");
    assert!(posts[0].contains("T legacy::detail::twice(T x)"), "{posts:#?}");
    assert!(posts[0].contains("acme::detail::Box<T>::get()"), "{posts:#?}");
}

/// An opening of `legacy` that refuses in two rounds, each time with a fresh
/// pin: the policy stays `Buffer`, so its conversion functions, written in one
/// macro expansion, refuse the cut (`stay_not_honoured`). Round 2 pins
/// `Stream` for its token-pasted reference (`crossing`), and in round 3 the
/// same opening refuses again for `Stream`'s conversions.
const CONVERSIONS: &str = "#pragma once
struct OpaqueB;
struct OpaqueS;
#define CONVERSIONS(T, O) \\
  inline T *unwrap(O *p) { return reinterpret_cast<T *>(p); } \\
  inline O *wrap(const T *p) { return reinterpret_cast<O *>(const_cast<T *>(p)); }
namespace legacy {
struct Buffer {};
CONVERSIONS(Buffer, OpaqueB)
struct Stream {};
CONVERSIONS(Stream, OpaqueS)
int unrelated();
namespace yaml {
struct Other {};
}
}
";

/// The relative member declarator `yaml::IO::set` waits behind the refused
/// opening each time it refuses with a fresh pin (rounds 1 and 3), and moves
/// with `IO` once the opening is cut. Under a one-retry cap the round-3
/// refusal pinned `IO` instead.
#[test]
fn relative_declarator_moves_after_its_opening_refuses_twice() {
    const IO_H: &str = "#pragma once
#include \"dep/base.h\"
namespace legacy {
namespace yaml {
struct IO { int set(int x); };
}
}
";
    const CPP: &str = "#include \"persistent.h\"
#include \"io.h\"
#define PASTE(a, b) a##b
using namespace legacy;
int yaml::IO::set(int x) { return x - 1; }
int g() { legacy::PASTE(Str, eam) s; (void)s; return 0; }
int main() { yaml::IO io; return io.set(1) + g(); }
";
    let (patch, report, summary) = split_moving_declarators::run_with_policy_and_verify(
        "rel-opening-refuses-twice",
        &[
            ("dep/base.h", "#pragma once\nnamespace legacy {\nint dep_anchor();\n}\n"),
            ("persistent.h", CONVERSIONS),
            ("io.h", IO_H),
            ("main.cpp", CPP),
        ],
        &["main.cpp"],
        "stay legacy::Buffer\n",
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let rounds = get_field(&summary, "rounds").and_then(Value::as_array).unwrap();
    let refused = |round: &Value, reason: &str| {
        get_u64(get_field(round, "sites_by_reason").unwrap(), reason).unwrap_or(0)
    };
    assert_eq!(rounds.len(), 4, "{summary:?}");
    for i in [0, 2] {
        assert_eq!(refused(&rounds[i], "stay_not_honoured"), 1, "round {}: {summary:?}", i + 1);
        assert_eq!(
            get_u64(&rounds[i], "lookup_retries"),
            Some(1),
            "round {}: the declarator waits for the opening: {summary:?}",
            i + 1
        );
    }
    assert_eq!(refused(&rounds[1], "crossing"), 1, "{summary:?}");
    assert!(rounds.iter().all(|r| refused(r, "declarator_placement_unknown") == 0), "{summary:?}");
    assert!(
        patch.contains("-namespace legacy {\n+namespace acme {\n namespace yaml {\n struct IO"),
        "IO moves:\n{patch}"
    );
    // `yaml` names only `acme::yaml` after the move, so the written
    // relative declarator is kept.
    assert!(!patch.contains("-int yaml::IO::set"), "{patch}");
    wp343_verified("rel-opening-refuses-twice", &report, &patch);
}
