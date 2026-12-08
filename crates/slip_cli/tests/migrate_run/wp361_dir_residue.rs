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
#[test]
fn wp361_kept_follower_through_a_pair_is_written_from_the_root() {
    let (patch, report) = wp343_run(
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
    assert!(
        patch.contains("\n using namespace legacy;\n-using namespace yaml;\n")
            && added(&patch, &["using namespace ::acme;", "using namespace ::legacy::yaml;"]),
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
#[test]
fn wp361_block_directive_through_a_pair_is_written_from_the_root() {
    let (patch, report) = wp343_run(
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
    assert!(
        added(&patch, &["using namespace ::acme;"])
            && patch.contains("using namespace ::legacy::sys::fs; return stays_fs() + "),
        "{patch}"
    );
    wp343_verified("block", &report, &patch);
}

/// Shape (a) in a header with two includers, each of which sees the empty
/// opening of `acme::yaml`: the header is written once, for both.
#[test]
fn wp361_kept_follower_in_a_header_is_written_for_every_includer() {
    let (patch, report) = wp343_run(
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
    assert!(
        patch.contains(
            "--- uses.h\n+++ uses.h\n@@ -1,4 +1,5 @@\n #pragma once\n #include \"own.h\"\n \
             using namespace legacy;\n-using namespace yaml;\n+using namespace ::acme;\n\
             +using namespace ::legacy::yaml;\n"
        ),
        "{patch}"
    );
    wp343_verified("kept-header", &report, &patch);
}

/// A chain whose middle follower's own nominee is split: `using namespace sys;`
/// is paired from the root (WP-351), and `using namespace fs;`, whose nominee
/// stays whole but has an empty opening of `acme::sys::fs` in the image, is kept
/// and written from the root.
#[test]
fn wp361_chain_with_a_split_follower_and_a_kept_follower() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys {\nint moving_sys();\n\nnamespace fs {\n\nint stays_fs();\n\n}\n}\n}\n";
    let (patch, report) = wp343_run(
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
    assert!(
        added(
            &patch,
            &[
                "using namespace ::acme;",
                "using namespace ::legacy::sys;",
                "using namespace ::acme::sys;",
                "using namespace ::legacy::sys::fs;",
            ]
        ),
        "{patch}"
    );
    wp343_verified("chain", &report, &patch);
}

/// Shape (a) in a header whose two includers see different images: only `a.cpp`
/// includes the movers' header (so only its image has the empty opening of
/// `acme::yaml`), and `b.cpp` sees `legacy` whole. Both walk `yaml` through the
/// directive the pair is written for, so both write the follower from the global
/// namespace, and the pair's own opening declares `acme` for `b.cpp`.
#[test]
fn wp361_kept_follower_in_a_header_whose_includers_see_different_images() {
    let (patch, report) = wp343_run(
        "kept-mixed",
        &[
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
        ],
        &["a.cpp", "b.cpp"],
    );
    assert!(added(&patch, &["using namespace ::legacy::yaml;"]), "{patch}");
    assert!(patch.contains("\n-using namespace yaml;\n"), "{patch}");
    wp343_verified("kept-mixed", &report, &patch);
}

/// Review attack: overloads a pair could hide or add, and ADL. `pick` has an
/// overload in `legacy` that moves, one in `legacy` that stays, and one in each
/// part of `legacy::yaml`; ADL finds the one beside `Node`. The rooted follower
/// and the pair keep every call's choice (`static_assert` on the return types).
#[test]
fn wp361_kept_follower_keeps_overloads_and_adl() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nlong pick(long);\n\
        namespace yaml { struct Node {}; int stays_yaml(); char pick(Node); }\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\nshort pick(short);\n\n\
        namespace yaml {\n\nint stays_yaml();\nint pick(int);\n\n}\n}\n";
    let (patch, report) = wp343_run(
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
    assert!(
        added(&patch, &["using namespace ::acme;", "using namespace ::legacy::yaml;"]),
        "{patch}"
    );
    wp343_verified("overloads", &report, &patch);
}

/// Shape (b) in an inline function of a header with two includers, one of which
/// includes the movers' header.
#[test]
fn wp361_block_directive_in_a_header_with_two_includers() {
    let (patch, report) = wp343_run(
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

/// A header's directive target that one includer writes from the global
/// namespace and another, for which it nominates a namespace outside the rule's,
/// keeps: the keep contests the edit, and no includer gets the other's image
/// (`wp343_run_edited` compiles every post-image with Clang).
fn assert_target_contested(tag: &str, files: &[(&str, &str)], spelled: &str) {
    let (patch, _, summary) = wp343_run_edited(tag, files, &["a.cpp", "b.cpp"], false);
    assert!(round_sites(&summary, 1, "contested") >= 1, "{tag}: {summary:?}\n{patch}");
    assert!(!patch.contains(spelled), "{tag}: {patch}");
}

/// Review attack, a relative name bound elsewhere: `uses.h`'s `using namespace
/// yaml;` nominates `legacy::yaml` in `a.cpp` (through `using namespace legacy;`)
/// and `::yaml` in `b.cpp`. `a.cpp` alone would write it `::legacy::yaml`;
/// `b.cpp`'s keep contests that.
#[test]
fn wp361_header_follower_bound_elsewhere_by_another_includer_is_contested() {
    assert_target_contested(
        "contest-yaml",
        &[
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
        ],
        "::legacy::yaml",
    );
}

/// Review attack, `sys` found as `::sys` and as `legacy::sys`: a header's block
/// directive `using namespace sys::fs;` nominates `legacy::sys::fs` in `a.cpp`
/// and `::sys::fs` in `b.cpp`.
#[test]
fn wp361_header_block_directive_bound_to_global_sys_elsewhere_is_contested() {
    assert_target_contested(
        "contest-sys",
        &[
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
        ],
        "::legacy::sys::fs",
    );
}

/// The same for a follower WP-351 pairs from the root (`using namespace sys;`,
/// whose nominee is split): before, `a.cpp`'s `::legacy::sys` was written over
/// `b.cpp`'s `::sys` and Clang rejected `b.cpp`.
#[test]
fn wp361_header_rooted_pair_bound_elsewhere_by_another_includer_is_contested() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys { int moving_sys(); }\n}\n";
    assert_target_contested(
        "contest-pair",
        &[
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
        ],
        "::legacy::sys",
    );
}

/// Shape (c)'s boundary: an operator defined through a pair whose declarator
/// Kiln certifies written from the global namespace (its return type ends in
/// `&`, so `::` does not glue to it) is written so, and the pair stands. A class
/// return type is the case Kiln certifies no form for
/// (`wp351_uncertified_declarator_through_a_pair_unpairs_it`).
#[test]
fn wp361_operator_declarator_after_a_reference_return_is_rooted() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; };\nBig &operator+=(Big &a, long b);\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace detail { int moving_detail(); }\n}\n";
    let (patch, report) = wp343_run(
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
    assert!(
        added(&patch, &["using namespace ::acme;"])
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
        added(&patch, &["using namespace ::acme;"])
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
