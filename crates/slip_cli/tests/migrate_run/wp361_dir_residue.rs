//! WP-361 (`spec/landed/migrate/WP-361.md`): a directive the image keeps (U1's
//! `keep`, or a directive in a function body) whose target, walked as written
//! through a paired directive, would find its namespace on both sides is written
//! from the global namespace toward its nominee, so the paired directive keeps its
//! pair. Each fixture runs end to end with real `clang++` on every post-image and
//! `slip verify` on every edited observer ([`wp343_run`]).
use super::*;

/// The read-only part of `legacy` that stays, with a `yaml` and a `sys::fs`.
const DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\n\
    namespace yaml { int stays_yaml(); }\n\
    namespace sys {\nint stays_sys();\nnamespace fs { int stays_fs(); }\n}\n}\n";

/// An owned opening of `legacy` whose first member moves and whose nested `yaml`
/// opening holds only stayers (a redeclaration of the dependency's function). The
/// split leaves an empty opening of `acme::yaml` in the image (`lib/Support`'s
/// `YAMLParser.h`).
const OWN_YAML: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\n\
    namespace yaml {\n\nint stays_yaml();\n\n}\n}\n";

/// The owned part of `legacy` and `legacy::sys::fs` that moves.
const OWN_FS: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
    namespace sys { namespace fs { int moving_fs(); } }\n}\n";

/// The definitions of [`OWN_FS`]'s movers.
const DEFS_FS: &str = "namespace legacy { int owned_fn() { return 1; } \
    namespace sys { namespace fs { int moving_fs() { return 3; } } } }\n";

/// The patch writes `lines` as consecutive added lines.
fn added(patch: &str, lines: &[&str]) -> bool {
    let mut block = String::new();
    for l in lines {
        block.push_str("\n+");
        block.push_str(l);
    }
    block.push('\n');
    patch.contains(&block)
}

/// Shape (a), `YAMLParser.cpp` and `YAMLTraits.cpp`: `using namespace yaml;`
/// follows `using namespace legacy;`, and U1 keeps it (`legacy::yaml` has no
/// movers' part). The first directive's pair `using namespace ::acme;` would make
/// `yaml` find `legacy::yaml` and the empty opening of `acme::yaml`, which demoted
/// that pair. The follower is written from the global namespace instead, and both
/// nominations are kept.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_kept_follower_through_a_pair_is_written_from_the_root() {
    let (patch, report, summary) = wp343_run_summary(
        "kept-follower",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace yaml;\n\
                 namespace legacy { int owned_fn() { return 1; } }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    if held_by_kiln("kept-follower", &summary, WP5160) {
        return;
    }
    assert!(
        patch.contains("\n-using namespace legacy;\n-using namespace yaml;\n")
            && added(
                &patch,
                &[
                    "using namespace legacy; using namespace ::acme;",
                    "using namespace ::legacy::yaml;"
                ]
            ),
        "{patch}"
    );
    wp343_verified("kept-follower", &report, &patch);
}

/// Shape (b), `FileOutputBuffer.cpp`: a directive in the body of a function that
/// stays (`using namespace sys::fs;`) is found through `using namespace legacy;`.
/// Its nominee keeps a part on each side, so its walk through the pair finds `sys`
/// on both sides. Its target is written from the global namespace toward the
/// stayers' part, the name through it that moves is written toward its entity, and
/// the first directive keeps its pair.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_block_directive_through_a_pair_is_written_from_the_root() {
    let (patch, report, summary) = wp343_run_summary(
        "block",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_FS),
            (
                "a.cpp",
                &format!(
                    "#include \"own.h\"\nusing namespace legacy;\nusing namespace legacy::sys;\n\
                     {DEFS_FS}\
                     namespace {{ struct W {{ int f() {{ using namespace sys::fs; \
                     return stays_fs() + moving_fs(); }} }}; }}\n\
                     int user() {{ return owned_fn() + dep_anchor() + stays_sys() + W().f(); }}\n"
                ),
            ),
        ],
        &["a.cpp"],
    );
    if held_by_kiln("block", &summary, WP5160) {
        return;
    }
    assert!(
        added(&patch, &["using namespace legacy; using namespace ::acme;"])
            && patch.contains("using namespace ::legacy::sys::fs; return stays_fs() + "),
        "{patch}"
    );
    wp343_verified("block", &report, &patch);
}

/// Shape (a) in a header with two includers, each of which sees the empty
/// opening of `acme::yaml`: the header is written once, for both.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_kept_follower_in_a_header_is_written_for_every_includer() {
    let (patch, report, summary) = wp343_run_summary(
        "kept-header",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            (
                "uses.h",
                "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace yaml;\n",
            ),
            (
                "a.cpp",
                "#include \"uses.h\"\nnamespace legacy { int owned_fn() { return 1; } }\n\
                 int user() { return owned_fn() + stays_yaml(); }\n",
            ),
            ("b.cpp", "#include \"uses.h\"\nint user2() { return dep_anchor() + stays_yaml(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
    if held_by_kiln("kept-header", &summary, WP5160) {
        return;
    }
    assert!(
        patch.contains(
            "--- uses.h\n+++ uses.h\n@@ -1,4 +1,4 @@\n #pragma once\n #include \"own.h\"\n\
             -using namespace legacy;\n-using namespace yaml;\n\
             +using namespace legacy; using namespace ::acme;\n+using namespace ::legacy::yaml;\n"
        ),
        "{patch}"
    );
    wp343_verified("kept-header", &report, &patch);
}

/// Shape (a) in a header whose two includers see different images: only `a.cpp`
/// includes the movers' header (so only its image has the empty opening of
/// `acme::yaml`), and `b.cpp` sees `legacy` whole. Both walk `yaml` through the
/// directive the pair is written for, so both write the follower from the global
/// namespace, and the pair's own opening declares `acme` for `b.cpp`. Review 1
/// found that Clang rejected `a.cpp` here before WP-361 too (`yaml` ambiguous: a
/// demoted pair made no claim, so the pair `b.cpp` wrote stood over `a.cpp`'s
/// kept follower); every includer now writes the header from the root.
///
/// WP-405: held by Kiln WP-5160 (group 1): the follower names a namespace
/// that keeps a part on each side; Kiln's projection refuses it
/// `QualifierUnstable` or `UnsupportedForm`.
#[test]
fn wp361_kept_follower_in_a_header_whose_includers_see_different_images() {
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", OWN_YAML),
        (
            "uses.h",
            "#pragma once\n#include \"dep/keep.h\"\nusing namespace legacy;\nusing namespace yaml;\n",
        ),
        (
            "a.cpp",
            "#include \"own.h\"\n#include \"uses.h\"\nnamespace legacy { int owned_fn() { return 1; } }\n\
                 int user() { return owned_fn() + stays_yaml(); }\n",
        ),
        ("b.cpp", "#include \"uses.h\"\nint user2() { return dep_anchor() + stays_yaml(); }\n"),
    ];
    if held_fallback_run("kept-mixed", &files, &["a.cpp", "b.cpp"], WP5160_MIXED) {
        return;
    }
    let patch = assert_fallback_run("kept-mixed", &files, &["a.cpp", "b.cpp"], (1, 0, false));
    assert!(added(&patch, &["using namespace ::legacy::yaml;"]), "{patch}");
    assert!(patch.contains("\n-using namespace yaml;\n"), "{patch}");
}

/// A chain whose middle follower's own nominee is split: `using namespace sys;`
/// is paired from the root (WP-351), and `using namespace fs;`, whose nominee
/// stays whole but has an empty opening of `acme::sys::fs` in the image, is kept
/// and written from the root.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_chain_with_a_split_follower_and_a_kept_follower() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys {\nint moving_sys();\n\nnamespace fs {\n\nint stays_fs();\n\n}\n}\n}\n";
    let (patch, report, summary) = wp343_run_summary(
        "chain",
        &[
            ("dep/keep.h", DEP),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n\
                 using namespace fs;\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 namespace sys { int moving_sys() { return 2; } } }\n\
                 int user() { return owned_fn() + stays_sys() + moving_sys() + stays_fs(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    if held_by_kiln("chain", &summary, WP5160) {
        return;
    }
    assert!(
        added(
            &patch,
            &[
                "using namespace legacy; using namespace ::acme;",
                "using namespace ::legacy::sys; using namespace ::acme::sys;",
                "using namespace ::legacy::sys::fs;",
            ]
        ),
        "{patch}"
    );
    wp343_verified("chain", &report, &patch);
}

/// Review attack: overloads a pair could hide or add, and ADL. `pick` has an
/// overload in `legacy` that moves, one in `legacy` that stays, and one in each
/// part of `legacy::yaml`; ADL finds the one beside `Node`. The rooted follower
/// and the pair keep every call's choice (`static_assert` on the return types).
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_kept_follower_keeps_overloads_and_adl() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nlong pick(long);\n\
        namespace yaml { struct Node {}; int stays_yaml(); char pick(Node); }\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\nshort pick(short);\n\n\
        namespace yaml {\n\nint stays_yaml();\nint pick(int);\n\n}\n}\n";
    let (patch, report, summary) = wp343_run_summary(
        "overloads",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace yaml;\n\
                 namespace legacy { int owned_fn() { return 1; } short pick(short s) { return s; } }\n\
                 static_assert(sizeof(pick(1)) == sizeof(int), \"int\");\n\
                 static_assert(sizeof(pick(1L)) == sizeof(long), \"long\");\n\
                 static_assert(sizeof(pick(short(1))) == sizeof(short), \"short\");\n\
                 static_assert(sizeof(pick(Node{})) == sizeof(char), \"adl\");\n\
                 int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    if held_by_kiln("overloads", &summary, WP5160) {
        return;
    }
    assert!(
        added(
            &patch,
            &["using namespace legacy; using namespace ::acme;", "using namespace ::legacy::yaml;"]
        ),
        "{patch}"
    );
    wp343_verified("overloads", &report, &patch);
}

/// Shape (b) in an inline function of a header with two includers, one of which
/// includes the movers' header.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_block_directive_in_a_header_with_two_includers() {
    let (patch, report, summary) = wp343_run_summary(
        "block-header",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_FS),
            (
                "uses.h",
                "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace legacy::sys;\n\
                 inline int helper() { using namespace sys::fs; return stays_fs() + moving_fs(); }\n",
            ),
            (
                "a.cpp",
                &format!(
                    "#include \"uses.h\"\n{DEFS_FS}int user() {{ return owned_fn() + helper(); }}\n"
                ),
            ),
            (
                "b.cpp",
                "#include \"uses.h\"\nint user2() { return dep_anchor() + stays_sys() + helper(); }\n",
            ),
        ],
        &["a.cpp", "b.cpp"],
    );
    if held_by_kiln("block-header", &summary, WP5160) {
        return;
    }
    assert!(patch.contains("{ using namespace ::legacy::sys::fs; return stays_fs() + "), "{patch}");
    wp343_verified("block-header", &report, &patch);
}

/// Boundary: a directive in the body of a function that moves is on the movers'
/// side and keeps its text; the name it finds that stays is written toward its
/// entity instead.
#[test]
fn wp361_block_directive_in_a_moving_function_is_not_rooted() {
    let (patch, report) = wp343_run(
        "block-mover",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_FS),
            (
                "a.cpp",
                &format!(
                    "#include \"own.h\"\nusing namespace legacy;\nusing namespace legacy::sys;\n{DEFS_FS}\
                     namespace legacy {{ int mover() {{ using namespace sys::fs; \
                     return stays_fs() + moving_fs(); }} }}\n\
                     int user() {{ return owned_fn() + dep_anchor() + stays_sys() + mover(); }}\n"
                ),
            ),
        ],
        &["a.cpp"],
    );
    assert!(
        patch.contains(
            "{ using namespace sys::fs; return ::legacy::sys::fs::stays_fs() + moving_fs(); }"
        ),
        "{patch}"
    );
    wp343_verified("block-mover", &report, &patch);
}

/// A round's `sites_by_reason` count.
fn round_sites(summary: &Value, round: usize, reason: &str) -> u64 {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!("{summary:?}") };
    get_field(&rounds[round - 1], "sites_by_reason").and_then(|s| get_u64(s, reason)).unwrap_or(0)
}

/// Verify rejects the image for one reason only: a directive's nomination the
/// image drops (`using namespace legacy;` kept without its pair).
fn assert_dropped_nomination(tag: &str, report: &Value, patch: &str) {
    assert_eq!(get_str(report, "verdict"), Some("not_verified"), "{tag}: {report:?}\n{patch}");
    let Some(Value::Array(groups)) = get_field(get_field(report, "findings").unwrap(), "groups")
    else {
        panic!("{tag}: {report:?}")
    };
    let names: Vec<_> = groups.iter().filter_map(|g| get_str(g, "name")).collect();
    assert!(
        !names.is_empty() && names.iter().all(|n| n.starts_with("<using_directive legacy")),
        "{tag}: {names:?}\n{patch}"
    );
}

/// A header's directive whose text another includer binds otherwise: the plan
/// completes in `rounds` rounds with `contested` (pinning) sites in the first,
/// no `pin none` site in any, and `fallback` directives in the fallback set at
/// the end; the header is not edited, `owned_fn` moves, and verify reports only
/// the dropped nomination. Returns the patch.
/// WP-405: the run of [`assert_header_target_completes`] is refused only by
/// `held`'s Kiln refusal (see [`held_by_kiln`]).
fn held_header_target(tag: &str, files: &[(&str, &str)], held: Held) -> bool {
    held_by_kiln(tag, &wp343_run_edited(tag, files, &["a.cpp", "b.cpp"], false).2, held)
}

fn assert_header_target_completes(
    tag: &str,
    files: &[(&str, &str)],
    (rounds, contested, fallback): (u64, u64, u64),
) -> String {
    let (patch, report, summary) = wp343_run_edited(tag, files, &["a.cpp", "b.cpp"], false);
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{tag}: {summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(rounds), "{tag}: {summary:?}");
    assert_eq!(round_sites(&summary, 1, "contested"), contested, "{tag}: {summary:?}");
    assert_eq!(pin_none_sites(&summary), 0, "{tag}: {summary:?}");
    assert_eq!(fallback_total(&summary, rounds as usize), fallback, "{tag}: {summary:?}");
    assert!(!patch.contains("--- uses.h"), "{tag}: {patch}");
    assert!(patch.contains("+namespace acme { int owned_fn() { return 1; }"), "{tag}: {patch}");
    assert_dropped_nomination(tag, &report, &patch);
    patch
}

/// Review attack, a relative name bound elsewhere: `uses.h`'s `using namespace
/// yaml;` nominates `legacy::yaml` in `a.cpp` (through `using namespace legacy;`)
/// and `::yaml` in `b.cpp`. `a.cpp` writes the header's target from the global
/// namespace and `b.cpp` keeps it: the contest adds the directive to the
/// fallback set (no pin), and in the second round both keep the text and `a.cpp`
/// demotes its pair; `legacy::yaml`'s stayer stays. The review's probe of this
/// fixture (the plan must complete, not refuse with an empty patch) is this test.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_header_follower_bound_elsewhere_by_another_includer_completes() {
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", OWN_YAML),
        ("uses.h", "using namespace yaml;\n"),
        (
            "a.cpp",
            "#include \"own.h\"\nusing namespace legacy;\n#include \"uses.h\"\n\
                 namespace legacy { int owned_fn() { return 1; } }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
        ),
        (
            "b.cpp",
            "namespace yaml { int b_yaml(); }\n#include \"uses.h\"\nint user2() { return b_yaml(); }\n",
        ),
    ];
    if held_header_target("contest-yaml", &files, WP5160) {
        return;
    }
    let patch = assert_header_target_completes("contest-yaml", &files, (2, 0, 1));
    assert!(
        patch.contains(
            "\n+}} namespace legacy { namespace yaml { int stays_yaml(); }} namespace acme { namespace yaml {\n"
        ),
        "{patch}"
    );
}

/// Review attack, `sys` found as `::sys` and as `legacy::sys`: a header's block
/// directive `using namespace sys::fs;` nominates `legacy::sys::fs` in `a.cpp`
/// and `::sys::fs` in `b.cpp`. `a.cpp` writes the directive from the global
/// namespace and the name through it that moves toward its entity, and `b.cpp`'s
/// keeps contest both: the directive joins the fallback set, so the first round
/// takes no pin. In the second the name's contest recurs and pins `moving_fs`,
/// which stays, and the rest moves in the third.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_header_block_directive_bound_to_global_sys_elsewhere_completes() {
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", OWN_FS),
        (
            "uses.h",
            "static int helper() { using namespace sys::fs; return stays_fs() + moving_fs(); }\n",
        ),
        (
            "a.cpp",
            &format!(
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace legacy::sys;\n\
                     #include \"uses.h\"\n{DEFS_FS}int user() {{ return owned_fn() + dep_anchor() + helper(); }}\n"
            ),
        ),
        (
            "b.cpp",
            "namespace sys { namespace fs { int stays_fs(); int moving_fs(); } }\n\
                 #include \"uses.h\"\nint user2() { return helper(); }\n",
        ),
    ];
    if held_header_target("contest-sys", &files, WP5160) {
        return;
    }
    let patch = assert_header_target_completes("contest-sys", &files, (3, 1, 1));
    assert!(
        patch.contains(
            "\n+namespace sys { namespace fs { }}} namespace legacy { namespace sys { namespace fs { \
             int moving_fs(); }}} namespace acme {"
        ),
        "{patch}"
    );
}

/// The same for a follower WP-351 pairs from the root (`using namespace sys;`,
/// whose nominee is split): `b.cpp`'s keep contests `a.cpp`'s `::legacy::sys`,
/// which pins the pair's subject `moving_sys`. In the second round `using namespace
/// sys;` is a kept follower `a.cpp` writes from the root, which `b.cpp`'s keep
/// contests again: the directive joins the fallback set, and the third round keeps
/// the text. `moving_sys` stays, the rest moves, and both images compile. On main
/// `a.cpp`'s spelling was written over `b.cpp`'s `::sys` and Clang rejected
/// `b.cpp`.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_header_rooted_pair_bound_elsewhere_by_another_includer_completes() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys { int moving_sys(); }\n}\n";
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", own),
        ("uses.h", "using namespace sys;\n"),
        (
            "a.cpp",
            "#include \"own.h\"\nusing namespace legacy;\n#include \"uses.h\"\n\
                 namespace legacy { int owned_fn() { return 1; } namespace sys { int moving_sys() { return 2; } } }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_sys() + moving_sys(); }\n",
        ),
        (
            "b.cpp",
            "namespace sys { int b_sys(); }\n#include \"uses.h\"\nint user2() { return b_sys(); }\n",
        ),
    ];
    if held_header_target("contest-pair", &files, WP5160) {
        return;
    }
    let patch = assert_header_target_completes("contest-pair", &files, (3, 1, 1));
    assert!(
        patch.contains(
            "\n+namespace sys { }} namespace legacy { namespace sys { int moving_sys(); }} \
             namespace acme { namespace sys { }\n"
        ),
        "{patch}"
    );
}

/// Shape (c)'s boundary: an operator defined through a pair whose declarator
/// Kiln certifies written from the global namespace (its return type ends in
/// `&`, so `::` does not glue to it) is written so, and the pair stands. With a
/// class return type a namespace-scope operator takes the parenthesized rooted
/// form (Kiln WP-4963,
/// `wp351_namespace_operator_declarator_through_a_pair_is_rooted`); a class
/// member's operator takes no rooted form
/// (`wp351_uncertified_declarator_through_a_pair_unpairs_it`).
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_operator_declarator_after_a_reference_return_is_rooted() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; };\nBig &operator+=(Big &a, long b);\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace detail { int moving_detail(); }\n}\n";
    let (patch, report, summary) = wp343_run_summary(
        "ref-operator",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 namespace detail { int moving_detail() { return 2; } } }\n\
                 Big &detail::operator+=(Big &a, long b) { a.v += int(b); return a; }\n\
                 int user() { Big x{1}; x += 2; return owned_fn() + dep_anchor() + moving_detail() + x.v; }\n",
            ),
        ],
        &["a.cpp"],
    );
    if held_by_kiln("ref-operator", &summary, WP5160) {
        return;
    }
    assert!(
        added(&patch, &["using namespace legacy; using namespace ::acme;"])
            && patch.contains("\n+Big &::legacy::detail::operator+=(Big &a, long b) {"),
        "{patch}"
    );
    wp343_verified("ref-operator", &report, &patch);
}

/// A directive in the body of a function that moves, found through the pair:
/// from `acme`, `yaml` is found only through `using namespace legacy;`, so it is
/// written from the global namespace as in a function that stays, and the pair
/// is kept.
#[test]
fn wp361_block_directive_in_a_moving_function_through_a_pair_is_written_from_the_root() {
    let (patch, report) = wp343_run(
        "mover-yaml",
        &[
            ("dep/keep.h", DEP),
            (
                "own.h",
                "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\nint mover();\n}\n",
            ),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nnamespace legacy { int owned_fn() { return 1; } \
                 int mover() { using namespace yaml; return stays_yaml(); } }\n\
                 int user() { return owned_fn() + dep_anchor() + mover(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(
        added(&patch, &["using namespace legacy; using namespace ::acme;"])
            && patch.contains("int mover() { using namespace ::legacy::yaml; return "),
        "{patch}"
    );
    wp343_verified("mover-yaml", &report, &patch);
}

/// Mutant: the `keep` of a directive target that nominates the rule's namespace
/// would sit on U1's own retarget of it (`using namespace legacy;` with all of
/// `legacy` moving), and the retarget would fail closed. Only a target that
/// nominates a namespace outside the rule's is kept.
#[test]
fn wp361_retargeted_directive_is_not_kept_by_its_own_observer() {
    let (patch, report) = wp343_run(
        "retarget",
        &[
            ("own.h", "#pragma once\nnamespace legacy {\nint owned_fn();\n}\n"),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\n\
                 namespace legacy { int owned_fn() { return 1; } }\nint user() { return owned_fn(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(
        patch.contains("\n-using namespace legacy;\n") && added(&patch, &["using namespace acme;"]),
        "{patch}"
    );
    wp343_verified("retarget", &report, &patch);
}

/// Boundary: a kept follower whose target is spelled by a macro has no site to
/// write it from the root at, so its walk demotes the pair as before and verify
/// reports the first directive's nomination; the image compiles.
#[test]
fn wp361_kept_follower_spelled_by_a_macro_demotes_the_pair() {
    let (patch, report) = wp343_run(
        "macro-follower",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            (
                "a.cpp",
                "#include \"own.h\"\n#define YAML_NS yaml\nusing namespace legacy;\n\
                 using namespace YAML_NS;\nnamespace legacy { int owned_fn() { return 1; } }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(!patch.contains("using namespace ::"), "{patch}");
    assert_eq!(get_str(&report, "verdict"), Some("not_verified"), "{patch}");
}

/// `own.h` with `n` more movers `m0..` in `legacy`, and `c.cpp` defining them.
fn many(own: &str, n: usize) -> (String, String) {
    let mut own = String::from(own.strip_suffix("}\n").unwrap());
    let mut defs = String::from("#include \"own.h\"\nnamespace legacy {\n");
    for i in 0..n {
        writeln!(own, "int m{i}();").unwrap();
        writeln!(defs, "int m{i}() {{ return {i}; }}").unwrap();
    }
    own.push_str("}\n");
    defs.push_str("}\n");
    (own, defs)
}

/// Review 1 (F1): the fixture of
/// [`wp361_header_follower_bound_elsewhere_by_another_includer_completes`] with
/// twelve more movers in `legacy`. Pinning the subjects of the pairs a contested
/// header follower was found through never cured the contest (each round the
/// next movers key the pair), and the pin budget refused the plan. Now the
/// header's directive joins the fallback set in the first round (no pin), and
/// the rest of `legacy` moves in the second.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_foreign_contest_with_many_movers_converges() {
    let (own, defs) = many(OWN_YAML, 12);
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", own.as_str()),
        ("uses.h", "using namespace yaml;\n"),
        (
            "a.cpp",
            "#include \"own.h\"\nusing namespace legacy;\n#include \"uses.h\"\n\
             namespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
        ),
        (
            "b.cpp",
            "namespace yaml { int b_yaml(); }\n#include \"uses.h\"\nint user2() { return b_yaml(); }\n",
        ),
        ("c.cpp", defs.as_str()),
    ];
    let (patch, _, summary) =
        wp343_run_edited("foreign-many", &files, &["a.cpp", "b.cpp", "c.cpp"], false);
    if held_by_kiln("foreign-many", &summary, WP5160) {
        return;
    }
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(2), "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    assert_eq!(fallback_total(&summary, 2), 1, "{summary:?}");
    assert!(patch.contains("+namespace acme {\n int m0() {"), "{patch}");
}

/// Review 1 (F1): the same with `b.cpp` binding `yaml` to `legacy::inner::yaml`,
/// a namespace inside the rule's (so no `keep` of the foreign kind is made).
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_inner_contest_with_many_movers_converges() {
    let (own, defs) = many(OWN_YAML, 12);
    let inner = "#pragma once\n#include \"dep/keep.h\"\n\
        namespace legacy { namespace inner { namespace yaml { int inner_yaml(); } } }\n";
    let files = [
        ("dep/keep.h", DEP),
        ("dep/inner.h", inner),
        ("own.h", own.as_str()),
        ("uses.h", "using namespace yaml;\n"),
        (
            "a.cpp",
            "#include \"own.h\"\nusing namespace legacy;\n#include \"uses.h\"\n\
             namespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
        ),
        (
            "b.cpp",
            "#include \"dep/inner.h\"\nusing namespace legacy::inner;\n#include \"uses.h\"\n\
             int user2() { return inner_yaml(); }\n",
        ),
        ("c.cpp", defs.as_str()),
    ];
    let (patch, _, summary) =
        wp343_run_edited("inner-many", &files, &["a.cpp", "b.cpp", "c.cpp"], false);
    if held_by_kiln("inner-many", &summary, WP5160) {
        return;
    }
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(2), "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
    assert_eq!(fallback_total(&summary, 2), 1, "{summary:?}");
    assert!(patch.contains("+namespace acme {\n int m0() {"), "{patch}");
}

/// Review 1 (F1): WP-351's header pair that one includer withholds for its
/// member operator declarator, with more movers in `legacy` than the pair's subjects
/// (`wp351_header_pair_contest_pins_only_the_pair_subjects`'s fixture). The
/// first round pins the pair's two subjects, as on main. In the second, `b.cpp`
/// writes the header's now-kept follower `using namespace detail;` from the root
/// and keeps the pair it was found through, which `a.cpp` withholds: both
/// directives join the fallback set (no pin), and the third round completes with
/// the rest of `legacy` moved.
#[test]
fn wp361_header_pair_contest_with_many_movers_converges() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; Big operator+(long b) const; };\n}\n}\n";
    let mut own = String::from(
        "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
         namespace detail { int moving_detail(); }\n",
    );
    let mut defs = String::from("#include \"own.h\"\nnamespace legacy {\n");
    for i in 0..12 {
        writeln!(own, "int m{i}();").unwrap();
        writeln!(defs, "int m{i}() {{ return {i}; }}").unwrap();
    }
    own.push_str("}\n");
    defs.push_str("}\n");
    let a = "#include \"uses.h\"\nnamespace legacy { int owned_fn() { return 1; } \
        namespace detail { int moving_detail() { return 2; } } }\n\
        Big detail::Big::operator+(long b) const { return Big{v + int(b)}; }\n\
        int user() { return owned_fn() + dep_anchor() + moving_detail() + (Big{1} + 2).v; }\n";
    let files = [
        ("dep/keep.h", dep),
        ("own.h", own.as_str()),
        (
            "uses.h",
            "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n",
        ),
        ("a.cpp", a),
        (
            "b.cpp",
            "#include \"uses.h\"\nint user2() { return owned_fn() + moving_detail() + dep_anchor(); }\n",
        ),
        ("c.cpp", defs.as_str()),
    ];
    let (patch, _, summary) =
        wp343_run_edited("many-movers", &files, &["a.cpp", "b.cpp", "c.cpp"], false);
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(3), "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(2), "{summary:?}");
    // WP-405: one fallback (main: two); round 1's `pin none` site is Kiln's
    // refusal (WP-5160), which the fallback cures.
    assert_eq!(fallback_total(&summary, 3), 1, "{summary:?}");
    assert_eq!(spell_codes(&summary), WP5160.codes, "{summary:?}");
    assert_eq!(pin_none_sites(&summary), 1, "{summary:?}");
    assert!(patch.contains("\n-namespace legacy {\n+namespace acme {\n int m0() {"), "{patch}");
}

/// The `pin none` sites of every round of a run (`pin_none_by_reason`, summed).
fn pin_none_sites(summary: &Value) -> u64 {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { return 0 };
    rounds
        .iter()
        .filter_map(|r| match get_field(r, "pin_none_by_reason") {
            Some(Value::Object(m)) => {
                Some(m.iter().filter_map(|(_, v)| get_u64_value(v)).sum::<u64>())
            }
            _ => None,
        })
        .sum()
}

fn get_u64_value(v: &Value) -> Option<u64> {
    if let Value::Int(n) = v { u64::try_from(*n).ok() } else { None }
}

/// The directive fallback set's size after round `round` (WP-361).
fn fallback_total(summary: &Value, round: usize) -> u64 {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!("{summary:?}") };
    get_u64(&rounds[round - 1], "fallback_total").unwrap_or_else(|| panic!("{summary:?}"))
}

/// [`wp361_run_soft`]'s result: the patch, verify's report, the run summary, and
/// each unit Clang rejects.
pub(super) type SoftRun = (String, Value, Value, Vec<String>);

/// A run of `files` whose Clang check records failures instead of failing the
/// test (so a known limit can be pinned): the patch, verify's report (`Null` when
/// nothing is edited), the run summary, and each unit Clang rejects. `extra` is
/// appended to `migrate run`'s arguments.
#[allow(clippy::too_many_lines)]
pub(super) fn wp361_run_soft(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    extra: &[&str],
) -> SoftRun {
    let mut clang_fail: Vec<String> = Vec::new();
    let root = test_root(&format!("wp361-{tag}"));
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let clangxx = oracle::oracle();
    let cdb = write_cdb(&src, clangxx.as_command_word(), tus);
    let migrate_store = root.join("migrate-store");
    let verify_store = root.join("verify-store");
    let (patch, vfs, decl, summary, report) = (
        root.join("final.patch"),
        root.join("vfs.json"),
        root.join("declared.decl"),
        root.join("summary.json"),
        root.join("verify-report.json"),
    );
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--store", &migrate_store),
        ("--patch", &patch),
        ("--vfs", &vfs),
        ("--declared", &decl),
        ("--summary", &summary),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    args.extend(os(extra));
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: migrate run: {out}\n{err}");
    let patch_text = fs::read_to_string(&patch).unwrap_or_default();
    for tu in tus {
        let output = clangxx
            .compile()
            .args(["-std=c++20", "-fsyntax-only"])
            .arg(format!("-I{}", src.display()))
            .arg("-ivfsoverlay")
            .arg(&vfs)
            .arg(src.join(tu))
            .output()
            .unwrap();
        if !output.status.success() {
            clang_fail.push(format!("{tu}: {}", String::from_utf8_lossy(&output.stderr)));
        }
    }
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--store", &verify_store),
        ("--owned", &src),
        ("--readonly", &dep),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: parse: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let summary = json::parse(&fs::read(&summary).unwrap()).unwrap();
    let Some(ov_hex) = get_str(&summary, "overlay") else {
        return (patch_text, Value::Null, summary, clang_fail);
    };
    let ov_id = Digest::from_hex(ov_hex).unwrap();
    wp343_publish_overlay(&migrate_store, &verify_store, &ov_id);
    let Some(Value::Array(units)) = get_field(&summary, "units") else { panic!("{tag}: units") };
    let ids: Vec<_> = units
        .iter()
        .filter(|unit| get_field(unit, "edited") == Some(&Value::Bool(true)))
        .map(|unit| get_str(unit, "observer").unwrap())
        .collect();
    if ids.is_empty() {
        return (patch_text, Value::Null, summary, clang_fail);
    }
    let selection = root.join("verify-observers");
    fs::write(&selection, ids.join("\n")).unwrap();
    let mut args = os(&["verify", "--round", "1", "--findings", "1000", "-j", "1"]);
    args.extend(["--plan".into(), plan.into(), "--overlay".into(), ov_id.to_string().into()]);
    for (flag, path) in [
        ("--store", verify_store.as_path()),
        ("--declared", &decl),
        ("--harness-selection", &selection),
        ("--report", &report),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert!(matches!(code, 0 | 1), "{tag}: verify: {out}\n{err}");
    (patch_text, json::parse(&fs::read(&report).unwrap()).unwrap(), summary, clang_fail)
}

/// Review 2's attack shapes: the run completes refusal-free in `rounds` rounds
/// with no `pin none` site in any round, no pin taken, and the fallback set at
/// `fallback` after the last, Clang accepts every post-image, and verify either
/// verifies it or reports only a dropped nomination (`dropped`). Returns the
/// patch.
/// WP-405: the run of [`assert_fallback_run`] is refused only by `held`'s
/// Kiln refusal (see [`held_by_kiln`]).
fn held_fallback_run(tag: &str, files: &[(&str, &str)], tus: &[&str], held: Held) -> bool {
    held_by_kiln(tag, &wp361_run_soft(tag, files, tus, &[]).2, held)
}

fn assert_fallback_run(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    expect: (u64, u64, bool),
) -> String {
    fallback_run(tag, files, tus, expect, None)
}

/// WP-405: [`assert_fallback_run`] where round 1 also refuses `pin_none` sites
/// with `held`'s Kiln code (no pin cures them) and the fallback that demotes
/// the pair cures them with the rest.
fn assert_fallback_run_past(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    expect: (u64, u64, bool),
    (held, pin_none): (Held, u64),
) -> String {
    fallback_run(tag, files, tus, expect, Some((held, pin_none)))
}

fn fallback_run(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    (rounds, fallback, dropped): (u64, u64, bool),
    past: Option<(Held, u64)>,
) -> String {
    let (patch, report, summary, clang) = wp361_run_soft(tag, files, tus, &[]);
    let shown = format!("{tag}\n{summary:?}\n--- report {report:?}\n--- patch\n{patch}");
    assert!(clang.is_empty(), "clang rejects a post-image: {clang:?}\n{shown}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{shown}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{shown}");
    if let Some((held, _)) = past {
        assert_eq!(spell_codes(&summary), held.codes, "{}: {shown}", held.request);
    }
    assert_eq!(pin_none_sites(&summary), past.map_or(0, |(_, n)| n), "{shown}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(rounds), "{shown}");
    assert_eq!(fallback_total(&summary, rounds as usize), fallback, "{shown}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "a pin: {shown}");
    if dropped {
        assert_dropped_nomination(tag, &report, &patch);
    } else {
        wp343_verified(tag, &report, &patch);
    }
    patch
}

/// Review 2 (F3): shape (a) in `a.cpp`'s own text, and `b.cpp` includes `a.cpp`.
/// Both includers write the follower from the root, so nothing is contested: the
/// plan completes in one round, `owned_fn` moves, and verify accepts.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_main_file_follower_included_by_another_unit() {
    let a = "#include \"own.h\"\nusing namespace legacy;\nusing namespace yaml;\n\
             namespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n";
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", OWN_YAML),
        ("a.cpp", a),
        ("b.cpp", "#include \"a.cpp\"\nint user2() { return user() + stays_yaml(); }\n"),
    ];
    if held_fallback_run("incl-a", &files, &["a.cpp", "b.cpp"], WP5160) {
        return;
    }
    let patch = assert_fallback_run("incl-a", &files, &["a.cpp", "b.cpp"], (1, 0, false));
    assert!(added(&patch, &["using namespace ::legacy::yaml;"]), "{patch}");
    assert!(patch.contains("+namespace acme { int owned_fn() { return 1; } }"), "{patch}");
}

/// Review 2 (F3): shape (b), a block directive in a function that stays, in
/// `a.cpp`'s own text, and `b.cpp` includes `a.cpp`.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_main_file_block_directive_included_by_another_unit() {
    let a = "#include \"own.h\"\nusing namespace legacy;\nusing namespace legacy::sys;\n\
             namespace legacy { int owned_fn() { return 1; } \
             namespace sys { namespace fs { int moving_fs() { return 3; } } } }\n\
             namespace { struct W { int f() { using namespace sys::fs; \
             return stays_fs() + moving_fs(); } }; }\n\
             int user() { return owned_fn() + dep_anchor() + stays_sys() + W().f(); }\n";
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", OWN_FS),
        ("a.cpp", a),
        ("b.cpp", "#include \"a.cpp\"\nint user2() { return user(); }\n"),
    ];
    if held_fallback_run("incl-b", &files, &["a.cpp", "b.cpp"], WP5160) {
        return;
    }
    let patch = assert_fallback_run("incl-b", &files, &["a.cpp", "b.cpp"], (1, 0, false));
    assert!(patch.contains("using namespace ::legacy::sys::fs;"), "{patch}");
    assert!(patch.contains("namespace acme"), "{patch}");
}

/// Review 2 (F5): shape (a) in a header with one includer. Nothing can contest
/// it, so it is written from the root as in a main file, and verify accepts.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_header_follower_single_includer() {
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", OWN_YAML),
        (
            "uses.h",
            "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace yaml;\n",
        ),
        (
            "a.cpp",
            "#include \"uses.h\"\nnamespace legacy { int owned_fn() { return 1; } }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
        ),
    ];
    if held_fallback_run("hdr-one", &files, &["a.cpp"], WP5160) {
        return;
    }
    let patch = assert_fallback_run("hdr-one", &files, &["a.cpp"], (1, 0, false));
    assert!(
        added(
            &patch,
            &["using namespace legacy; using namespace ::acme;", "using namespace ::legacy::yaml;"]
        ),
        "{patch}"
    );
}

/// The shared-root fixture: the root directive in a shared header `uses.h`;
/// `a.cpp` writes the follower `using namespace yaml;` in its own text and `b.cpp`
/// gets the same follower from `fol.h` (`fol`, so a macro can spell it).
fn shared_root_files<'a>(own: &'a str, fol: &'a str) -> Vec<(&'a str, &'a str)> {
    vec![
        ("dep/keep.h", DEP),
        ("own.h", own),
        ("uses.h", "#pragma once\n#include \"own.h\"\nusing namespace legacy;\n"),
        ("fol.h", fol),
        (
            "a.cpp",
            "#include \"uses.h\"\nusing namespace yaml;\n\
             namespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
        ),
        (
            "b.cpp",
            "#include \"uses.h\"\n#include \"fol.h\"\nint user2() { return owned_fn() + stays_yaml(); }\n",
        ),
    ]
}

/// Review 2 (F4): `a.cpp`'s and `b.cpp`'s followers (one in a main file, one in a
/// header) are both written from the root, so both includers write `uses.h`'s
/// pair: one round, and `c.cpp`'s twelve more movers move too.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_shared_root_directive_followers_in_main_and_header() {
    let (own, defs) = many(OWN_YAML, 12);
    let mut files = shared_root_files(&own, "#pragma once\nusing namespace yaml;\n");
    files.push(("c.cpp", defs.as_str()));
    if held_fallback_run("shared-root", &files, &["a.cpp", "b.cpp", "c.cpp"], WP5160) {
        return;
    }
    let patch =
        assert_fallback_run("shared-root", &files, &["a.cpp", "b.cpp", "c.cpp"], (1, 0, false));
    assert!(patch.contains("+namespace acme {\n int m0() {"), "{patch}");
    assert!(added(&patch, &["using namespace legacy; using namespace ::acme;"]), "{patch}");
}

/// Review 2 (F4): the same with no extra movers.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_shared_root_directive_followers_in_main_and_header_small() {
    let files = shared_root_files(OWN_YAML, "#pragma once\nusing namespace yaml;\n");
    if held_fallback_run("shared-root-small", &files, &["a.cpp", "b.cpp"], WP5160) {
        return;
    }
    let patch =
        assert_fallback_run("shared-root-small", &files, &["a.cpp", "b.cpp"], (1, 0, false));
    assert!(added(&patch, &["using namespace legacy; using namespace ::acme;"]), "{patch}");
}

/// Review 2 (F4), the demoting includer: `b.cpp`'s follower is spelled by a macro,
/// so `b.cpp` keeps its text and demotes `uses.h`'s pair, which `a.cpp` writes.
/// The demotion claims the pair's site, the contest adds `uses.h`'s directive to
/// the fallback set (no pin), and the second round withholds the pair in every
/// includer: Clang accepts both units, and verify reports the dropped nomination.
#[test]
fn wp361_demoted_pair_in_a_shared_header_falls_back() {
    let files = shared_root_files(
        OWN_YAML,
        "#pragma once\n#define YAML_NS yaml\nusing namespace YAML_NS;\n",
    );
    let patch = assert_fallback_run_past(
        "shared-demote",
        &files,
        &["a.cpp", "b.cpp"],
        (2, 1, true),
        (WP5160, 1),
    );
    assert!(!patch.contains("using namespace ::acme;"), "{patch}");
}

/// The patch line of `owned_fn`'s definition moving. Review 3 (F6): in each
/// fixture below, the round in which the fallback set grows takes none of its
/// pins, so `owned_fn` moves as on main.
const MOVES: &str = "+namespace acme { int owned_fn() { return 1; } }";

/// Review 3: `a.cpp`'s own follower `using namespace yaml;`, which `a.cpp`
/// writes from the root, and `b.cpp` includes `a.cpp` where `yaml` names `::yaml`
/// (a unity-style include that skips `a.cpp`'s `using namespace legacy;`). The
/// contest adds the follower to the fallback set in the first round (no pin), and
/// the second keeps its text: `owned_fn` moves.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp361_main_file_follower_contested_by_an_includer() {
    let a = "#include \"own.h\"\n#ifndef IN_B\nusing namespace legacy;\n#endif\nusing namespace yaml;\n\
             #ifndef IN_B\nnamespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n#endif\n";
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", OWN_YAML),
        ("a.cpp", a),
        (
            "b.cpp",
            "namespace yaml { int b_yaml(); }\n#define IN_B\n#include \"a.cpp\"\nint user2() { return b_yaml(); }\n",
        ),
    ];
    if held_fallback_run("incl-contest", &files, &["a.cpp", "b.cpp"], WP5160) {
        return;
    }
    let patch = assert_fallback_run("incl-contest", &files, &["a.cpp", "b.cpp"], (2, 1, true));
    assert!(patch.contains(MOVES), "{patch}");
}

/// Review 3 (F6, probe 1): `a.cpp` holds the root directive, its follower and a
/// use of the mover `owned_fn`; `b.cpp` includes `a.cpp` and adds a follower
/// spelled by a macro, so it demotes the pair `a.cpp` writes. The same
/// disagreement splits the use: `a.cpp` keeps `owned_fn()` as written and `b.cpp`
/// requalifies it. The first round's contests add both directives to the
/// fallback set, and its pin of `owned_fn` (the use's contest) is not taken; in
/// the second both includers demote and agree, as on main. Under review 3's head
/// the pin stuck and the plan was refused with an empty patch.
#[test]
fn wp361_main_file_pair_demoted_by_an_includer() {
    let a = "#include \"own.h\"\nusing namespace legacy;\nusing namespace yaml;\n\
             namespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n";
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", OWN_YAML),
        ("a.cpp", a),
        (
            "b.cpp",
            "#include \"a.cpp\"\n#define YNS yaml\nusing namespace YNS;\nint user2() { return user() + stays_yaml(); }\n",
        ),
    ];
    // WP-405: one fallback (main: two); round 1's `pin none` site is Kiln's
    // refusal (WP-5160), which the fallback cures.
    let patch = assert_fallback_run_past(
        "incl-demote",
        &files,
        &["a.cpp", "b.cpp"],
        (2, 1, true),
        (WP5160, 1),
    );
    assert!(patch.contains(MOVES), "{patch}");
}

/// The same with twelve more movers in `c.cpp`: they move with `owned_fn`, still
/// in two rounds with no pin.
#[test]
fn wp361_main_file_pair_demoted_by_an_includer_with_many_movers() {
    let (own, defs) = many(OWN_YAML, 12);
    let a = "#include \"own.h\"\nusing namespace legacy;\nusing namespace yaml;\n\
             namespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml() + m0(); }\n";
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", own.as_str()),
        ("a.cpp", a),
        (
            "b.cpp",
            "#include \"a.cpp\"\n#define YNS yaml\nusing namespace YNS;\nint user2() { return user() + stays_yaml(); }\n",
        ),
        ("c.cpp", defs.as_str()),
    ];
    // WP-405: one fallback (main: two); round 1's `pin none` site is Kiln's
    // refusal (WP-5160), which the fallback cures.
    let patch = assert_fallback_run_past(
        "incl-demote-many",
        &files,
        &["a.cpp", "b.cpp", "c.cpp"],
        (2, 1, true),
        (WP5160, 1),
    );
    assert!(patch.contains(MOVES), "{patch}");
    assert!(patch.contains("+namespace acme {\n int m0() {"), "{patch}");
}

/// Review 3: three includers of `uses.h`'s root directive: `a.cpp` roots its own
/// follower, `b.cpp` demotes the pair (a follower spelled by a macro in `fol.h`),
/// and `c.cpp` roots a header follower (`fol2.h`); twelve more movers in `d.cpp`.
/// The first round adds `uses.h`'s directive to the fallback set, and the rest of
/// `legacy` moves in the second.
#[test]
fn wp361_three_includers_one_demotes() {
    let (own, defs) = many(OWN_YAML, 12);
    let mut files =
        shared_root_files(&own, "#pragma once\n#define YAML_NS yaml\nusing namespace YAML_NS;\n");
    files.extend([
        ("fol2.h", "#pragma once\nusing namespace yaml;\n"),
        (
            "c.cpp",
            "#include \"uses.h\"\n#include \"fol2.h\"\nint user3() { return m0() + stays_yaml(); }\n",
        ),
        ("d.cpp", defs.as_str()),
    ]);
    let patch = assert_fallback_run_past(
        "three",
        &files,
        &["a.cpp", "b.cpp", "c.cpp", "d.cpp"],
        (2, 1, true),
        (WP5160, 2),
    );
    assert!(patch.contains(MOVES), "{patch}");
    assert!(patch.contains("+namespace acme {\n int m0() {"), "{patch}");
}

/// Review 3 (F6, probe 2): `uses.h` holds the root directive and an inline
/// function that calls the mover `owned_fn`. `a.cpp` roots its follower and writes
/// the pair (so it keeps `owned_fn()` as written); `b.cpp` demotes the pair (a
/// follower spelled by a macro in `fol.h`), so it requalifies the same call.
/// Twelve more movers in `c.cpp`. The first round adds `uses.h`'s directive to
/// the fallback set and does not take its pin of `owned_fn`; in the second both
/// includers demote and agree, as on main, and `owned_fn` moves with the rest.
/// Under review 3's head the pin stuck and `owned_fn` stayed.
#[test]
fn wp361_shared_use_under_a_demoted_pair() {
    let (own, defs) = many(OWN_YAML, 12);
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", own.as_str()),
        (
            "uses.h",
            "#pragma once\n#include \"own.h\"\nusing namespace legacy;\n\
             inline int shared_use() { return owned_fn(); }\n",
        ),
        ("fol.h", "#pragma once\n#define YAML_NS yaml\nusing namespace YAML_NS;\n"),
        (
            "a.cpp",
            "#include \"uses.h\"\nusing namespace yaml;\n\
             namespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return shared_use() + dep_anchor() + stays_yaml(); }\n",
        ),
        (
            "b.cpp",
            "#include \"uses.h\"\n#include \"fol.h\"\nint user2() { return shared_use() + stays_yaml(); }\n",
        ),
        ("c.cpp", defs.as_str()),
    ];
    let patch = assert_fallback_run_past(
        "shared-use",
        &files,
        &["a.cpp", "b.cpp", "c.cpp"],
        (2, 1, true),
        (WP5160, 1),
    );
    assert!(patch.contains(MOVES), "{patch}");
    assert!(patch.contains("+namespace acme {\n int m0() {"), "{patch}");
}

/// Review 3's ruling B, bounded: the fixture of
/// `wp351_contested_header_target_pins_the_pair_subjects` with twelve more movers
/// in `legacy::sys`. Two rounds grow the fallback set (no pins, not counted
/// toward the round limit), `b.cpp`'s refusal at the fallen `using namespace
/// sys;`, whose nominee its image no longer declares on the stayers' side, pins
/// only that pair's subject `moving_sys` in the third, and nothing grows or pins
/// after it: the fourth completes, within the test's limit of 4 rounds plus the
/// 2 directives of the set, and the other movers move.
#[test]
fn wp361_fallback_refusal_with_many_movers_is_bounded() {
    let mut own = String::from(
        "#pragma once\nnamespace legacy {\nint owned_fn();\nnamespace sys {\nint moving_sys();\n",
    );
    let mut defs = String::from("#include \"own.h\"\nnamespace legacy { namespace sys {\n");
    for i in 0..12 {
        writeln!(own, "int m{i}();").unwrap();
        writeln!(defs, "int m{i}() {{ return {i}; }}").unwrap();
    }
    own.push_str("}\n}\n");
    defs.push_str("} }\n");
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", own.as_str()),
        ("uses.h", "#pragma once\nusing namespace legacy;\nusing namespace sys;\n"),
        (
            "a.cpp",
            "#include \"dep/keep.h\"\n#include \"own.h\"\n#include \"uses.h\"\n\
             namespace legacy { int owned_fn() { return 1; } namespace sys { int moving_sys() { return 2; } } }\n\
             int user() { return owned_fn() + stays_sys() + moving_sys(); }\n",
        ),
        (
            "b.cpp",
            "#include \"own.h\"\n#include \"uses.h\"\nint user2() { return moving_sys(); }\n",
        ),
        ("c.cpp", defs.as_str()),
    ];
    let (patch, _, summary) =
        wp343_run_edited("bounded", &files, &["a.cpp", "b.cpp", "c.cpp"], false);
    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else { panic!("{summary:?}") };
    let per_round =
        |key: &str| -> Vec<u64> { rounds.iter().map(|r| get_u64(r, key).unwrap_or(0)).collect() };
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(per_round("fallback_added"), [1, 1, 0, 0], "{summary:?}");
    assert_eq!(per_round("pins_added"), [0, 0, 1, 0], "{summary:?}");
    assert_eq!(round_sites(&summary, 3, "directive_visibility_unknown"), 1, "{summary:?}");
    assert_eq!(pin_none_sites(&summary), 0, "{summary:?}");
    let limit = get_u64(&summary, "max_rounds").unwrap();
    assert!(rounds.len() as u64 <= limit + fallback_total(&summary, rounds.len()), "{summary:?}");
    assert!(
        patch.contains("}} namespace legacy { namespace sys { int moving_sys() { return 2; } }}"),
        "{patch}"
    );
    let c_moves =
        "\n-namespace legacy { namespace sys {\n+namespace acme { namespace sys {\n int m0()";
    assert!(patch.contains(c_moves), "{patch}");
    let own_split = "\n+}} namespace legacy { namespace sys { int moving_sys(); }} \
        namespace acme { namespace sys {\n int m0();\n";
    assert!(patch.contains(own_split), "{patch}");
}

/// Review 4 (F7), spec "The run ends" (`spec/landed/migrate/WP-361.md`): a
/// round that grows the fallback set does not count toward `--max-rounds`.
/// WP-351's contested header target under `--max-rounds 2`: its first two rounds
/// grow the set and take no pin, the third takes `b.cpp`'s refusal's pin
/// (`moving_sys`), and the fourth completes. Only the last two count, so the run
/// completes within the limit. Counted, the limit would end the run after the
/// second growth round with the plan incomplete. The run is the one
/// `wp351_contested_header_target_pins_the_pair_subjects` reads (shared, so its
/// cost is paid once).
#[test]
fn wp361_growth_rounds_do_not_count_toward_the_round_limit() {
    let (patch, _, summary, clang) = wp351_relative_directive::contested_header_target_run();
    let shown = format!("{summary:?}\n--- patch\n{patch}");
    assert!(clang.is_empty(), "clang rejects a post-image: {clang:?}\n{shown}");
    assert_eq!(get_u64(summary, "max_rounds"), Some(2), "{shown}");
    assert_eq!(get_str(summary, "plan_state"), Some("complete"), "{shown}");
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{shown}");
    assert_eq!(get_u64(summary, "rounds_run"), Some(4), "{shown}");
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!("{shown}") };
    let per_round =
        |key: &str| -> Vec<u64> { rounds.iter().map(|r| get_u64(r, key).unwrap_or(0)).collect() };
    assert_eq!(per_round("fallback_added"), [1, 1, 0, 0], "{shown}");
    assert_eq!(per_round("pins_added"), [0, 0, 1, 0], "{shown}");
    assert_eq!(pin_none_sites(summary), 0, "{shown}");
    assert!(
        patch.contains("}} namespace legacy { namespace sys { int moving_sys() { return 2; } }}"),
        "{patch}"
    );
}

/// Known limit (review 4, F9), wanting a Kiln record: the openings of a
/// namespace visible at a using-directive's position. The image test that
/// decides how a directive is written (the openings' placement, which WP-351's
/// rooted pair and WP-361's refusal at a fallen directive both use) asks whether
/// the unit's image declares a stayers' opening of the nominee anywhere in the
/// unit, not before the directive. WP-351's contested header target, with two
/// second includers, `b.cpp` and `c.cpp`, that include the read-only header only
/// after `uses.h`: their stayers' openings of `legacy` and `legacy::sys` follow
/// both directives. The test finds them, so they write `uses.h` as `a.cpp` does
/// (no contest, one round): `using namespace legacy;` kept beside its pair and
/// `using namespace ::legacy::sys;`, both naming, where they stand, a namespace
/// those images declare no opening of yet. Clang rejects both images, and so
/// does verify (`not_parsed`). Kiln knows which openings precede the directive;
/// Slip may not work it out from the unit's text (no second reader), so the fix
/// waits on a Kiln record (WP-368). Until then such an image must never be
/// accepted: each test fails if verify ever accepts its unit's observer. The two
/// includers share one run (its cost paid once).
fn stayers_after_the_directives_run() -> &'static SoftRun {
    static RUN: std::sync::OnceLock<SoftRun> = std::sync::OnceLock::new();
    RUN.get_or_init(|| {
        let later = "#include \"own.h\"\n#include \"uses.h\"\n#include \"dep/keep.h\"\n";
        let (b, c) = (
            format!("{later}int user2() {{ return moving_sys(); }}\n"),
            format!("{later}int user3() {{ return moving_sys() + stays_sys(); }}\n"),
        );
        let a = "#include \"dep/keep.h\"\n#include \"own.h\"\n#include \"uses.h\"\n\
             namespace legacy { int owned_fn() { return 1; } namespace sys { int moving_sys() { return 2; } } }\n\
             int user() { return owned_fn() + stays_sys() + moving_sys(); }\n";
        let files = [
            ("dep/keep.h", DEP),
            (
                "own.h",
                "#pragma once\nnamespace legacy {\nint owned_fn();\n\
                 namespace sys { int moving_sys(); }\n}\n",
            ),
            ("uses.h", "#pragma once\nusing namespace legacy;\nusing namespace sys;\n"),
            ("a.cpp", a),
            ("b.cpp", b.as_str()),
            ("c.cpp", c.as_str()),
        ];
        wp361_run_soft("late-stayers", &files, &["a.cpp", "b.cpp", "c.cpp"], &[])
    })
}

/// [`stayers_after_the_directives_run`] for `unit`: never accepted, and today's
/// outcome (one refusal-free round, the plan complete, Clang rejecting `unit`'s
/// image at `uses.h`'s `using namespace legacy;`, verify `not_parsed`).
///
/// WP-405: held by Kiln WP-5160 (group 1): Kiln's projection refuses a name
/// through `using namespace sys;` (`QualifierUnstable`), so the plan is refused
/// and nothing is written (never accepted either).
fn assert_stayers_after_the_directives(unit: &str) {
    let (patch, report, summary, clang) = stayers_after_the_directives_run();
    if held_by_kiln("late-stayers", summary, WP5160) {
        return;
    }
    let shown =
        format!("{summary:?}\n--- report {report:?}\n--- clang {clang:?}\n--- patch\n{patch}");
    let Some(Value::Array(units)) = get_field(summary, "units") else { panic!("{shown}") };
    let obs = units
        .iter()
        .find(|u| get_str(u, "main_path").is_some_and(|p| p.ends_with(&format!("/{unit}"))))
        .and_then(|u| get_str(u, "observer"))
        .unwrap_or_else(|| panic!("{unit}: {shown}"));
    // Never accepted (never wrong): the observer is selected, not among the
    // accepting ones, and verify's verdict is not `verified`.
    let ids = |key: &str| -> Vec<&str> {
        match get_field(report, key) {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|v| if let Value::Str(s) = v { Some(s.as_str()) } else { None })
                .collect(),
            _ => panic!("{key}: {shown}"),
        }
    };
    assert!(ids("selected_observers").contains(&obs), "{unit}: {shown}");
    assert!(!ids("accepting_observers").contains(&obs), "WRONG: verify accepts {unit}: {shown}");
    assert_ne!(get_str(report, "verdict"), Some("verified"), "WRONG: {shown}");
    // Today's outcome.
    assert_eq!(get_str(summary, "plan_state"), Some("complete"), "{shown}");
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{shown}");
    assert_eq!(get_u64(summary, "rounds_run"), Some(1), "{shown}");
    assert_eq!(fallback_total(summary, 1), 0, "{shown}");
    assert!(
        added(
            patch,
            &[
                "using namespace legacy; using namespace ::acme;",
                "using namespace ::legacy::sys; using namespace ::acme::sys;"
            ]
        ),
        "{patch}"
    );
    assert_eq!(clang.len(), 2, "only the late includers fail: {shown}");
    assert!(
        clang.iter().any(|c| c.starts_with(&format!("{unit}: "))
            && c.contains("uses.h:2:17: error: expected namespace name")),
        "{unit}: {shown}"
    );
    assert_eq!(get_str(report, "verdict"), Some("not_verified"), "{shown}");
    let observers = get_field(report, "observers").unwrap();
    assert_eq!(get_u64(observers, "verified"), Some(1), "{shown}");
    assert_eq!(get_u64(observers, "not_parsed"), Some(2), "{shown}");
    let Some(Value::Array(not_verified)) = get_field(report, "not_verified") else {
        panic!("{shown}")
    };
    assert!(
        not_verified
            .iter()
            .any(|o| get_str(o, "observer") == Some(obs)
                && get_str(o, "state") == Some("not_parsed")),
        "{unit}: {shown}"
    );
}

/// F9 with an includer that uses the movers' `moving_sys` only (`b.cpp`).
#[test]
fn wp361_known_limit_stayers_opened_after_the_directives() {
    assert_stayers_after_the_directives("b.cpp");
}

/// F9 with an includer that also uses the stayer `stays_sys` (`c.cpp`).
#[test]
fn wp361_known_limit_stayers_opened_after_the_directives_used() {
    assert_stayers_after_the_directives("c.cpp");
}
