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
/// split leaves an opening of `acme::yaml` with the directive alone in the image: one with
/// nothing in it would not be written (WP-932), as in `lib/Support`'s `YAMLParser.h`.
const OWN_YAML: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\n\
    namespace yaml {\n#define OWN_YAML 1\nint stays_yaml();\n\n}\n}\n";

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
        added(&patch, &["using namespace legacy; using namespace ::acme;"])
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
#[test]
fn wp361_kept_follower_in_a_header_whose_includers_see_different_images() {
    let patch = assert_fallback_run(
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
        false,
    );
    assert!(added(&patch, &["using namespace ::legacy::yaml;"]), "{patch}");
    assert!(patch.contains("\n-using namespace yaml;\n"), "{patch}");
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
                 int user() { return owned_fn() + dep_anchor() + stays_yaml() + pick(1); }\n",
            ),
        ],
        &["a.cpp"],
    );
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
pub(super) fn round_sites(summary: &Value, round: usize, reason: &str) -> u64 {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!("{summary:?}") };
    get_field(&rounds[round - 1], "sites_by_reason").and_then(|s| get_u64(s, reason)).unwrap_or(0)
}

/// Verify rejects the image for one reason only: a directive's nomination the
/// image drops (`using namespace legacy;` kept without its pair).
fn assert_dropped_nomination(tag: &str, report: &Value, patch: &str) {
    let names = lost_directives(tag, report, patch);
    assert!(
        names.iter().all(|n| n.starts_with("<using_directive legacy")),
        "{tag}: {names:?}\n{patch}"
    );
}

/// The names in the findings of a report that does not accept the image. All are
/// directives.
fn lost_directives(tag: &str, report: &Value, patch: &str) -> Vec<String> {
    assert_eq!(get_str(report, "verdict"), Some("not_verified"), "{tag}: {report:?}\n{patch}");
    let Some(Value::Array(groups)) = get_field(get_field(report, "findings").unwrap(), "groups")
    else {
        panic!("{tag}: {report:?}")
    };
    let names: Vec<_> =
        groups.iter().filter_map(|g| get_str(g, "name")).map(str::to_owned).collect();
    assert!(
        !names.is_empty() && names.iter().all(|n| n.starts_with("<using_directive ")),
        "{tag}: {names:?}\n{patch}"
    );
    names
}

/// Review attack, a relative name bound elsewhere: `uses.h`'s `using namespace
/// yaml;` nominates `legacy::yaml` in `a.cpp` (through `using namespace legacy;`)
/// and `::yaml` in `b.cpp`. `a.cpp` would write the header's target from the global
/// namespace, where `b.cpp` has no `legacy`: nothing is published.
#[test]
fn wp361_header_follower_bound_elsewhere_by_another_includer_is_a_conflict() {
    let files = |own| {
        [
            ("dep/keep.h", DEP),
            ("own.h", own),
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
        ]
    };
    let tus = ["a.cpp", "b.cpp"];
    assert_eq!(wp343_refused("contest-yaml", &files(OWN_YAML), &tus), ["sema_no_member uses.h:1"]);
    // With nothing in `acme::yaml` it is not written, and the pair can stand (WP-932).
    let own = OWN_YAML.replace("#define OWN_YAML 1", "");
    let (patch, report, _) = wp343_run_edited("contest-yaml-around", &files(&own), &tus, false);
    assert!(patch.contains("+using namespace legacy; using namespace ::acme;"), "{patch}");
    // Only `a.cpp` is edited, so the report is of that one reader.
    let observers = get_field(&report, "observers").unwrap();
    assert_eq!(get_u64(observers, "selected"), Some(1), "{report:?}");
    assert_eq!(get_u64(observers, "verified"), Some(1), "{report:?}");
}

/// Review attack, `sys` found as `::sys` and as `legacy::sys`: a header's block
/// directive `using namespace sys::fs;` nominates `legacy::sys::fs` in `a.cpp`
/// and `::sys::fs` in `b.cpp`. What `a.cpp` writes names nothing in `b.cpp`, so
/// nothing is published. `own_fs` keeps an `acme::sys::fs` in the image: without it
/// `sys` is not opened there (WP-932).
#[test]
fn wp361_header_block_directive_bound_to_global_sys_elsewhere_is_a_conflict() {
    let own = OWN_FS.replace("int moving_fs(); ", "int moving_fs(); int own_fs(); ");
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", &own),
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
    assert_eq!(
        wp343_refused("contest-sys", &files, &["a.cpp", "b.cpp"]),
        ["sema_no_member uses.h:1", "sema_no_member uses.h:1", "sema_undeclared_var_use uses.h:1"]
    );
}

/// The same for a follower WP-351 pairs from the root (`using namespace sys;`,
/// whose nominee is split): `b.cpp` finds `::sys` there. Main once wrote `a.cpp`'s
/// spelling over it, and Clang rejected `b.cpp`.
#[test]
fn wp361_header_rooted_pair_bound_elsewhere_by_another_includer_is_a_conflict() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys {\n#define OWN_SYS 1\nint moving_sys(); }\n}\n";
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
    assert_eq!(
        wp343_refused("contest-pair", &files, &["a.cpp", "b.cpp"]),
        ["sema_no_member uses.h:1", "sema_no_member uses.h:1"]
    );
}

/// Shape (c)'s boundary: an operator defined through a pair whose declarator
/// Kiln certifies written from the global namespace (its return type ends in
/// `&`, so `::` does not glue to it) is written so, and the pair stands. The
/// class-return case can use a shorter qualified spelling in a split image
/// with the certified old leg. A class member's operator takes no rooted form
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

/// The observers of the same directive disagree about whether its old
/// nomination remains valid. Only a.cpp sees a retained opening at the point.
/// A single header edit cannot retain the old leg for a.cpp and drop it for
/// b.cpp, so it is dropped, and a.cpp qualifies the name it found there.
#[test]
fn header_directive_of_observers_that_disagree_on_the_old_nomination() {
    let (patch, report, summary) = wp343_run_summary(
        "projected-old-leg-header",
        &[
            ("dep/retained.h", "namespace legacy { inline int kept() { return 1; } }\n"),
            (
                "using.h",
                "namespace legacy { inline int moved() { return 2; } }\n\
                 namespace legacy { inline int independent() { return 3; } }\n\
                 using namespace legacy;\n",
            ),
            (
                "a.cpp",
                "#include \"dep/retained.h\"\n#include \"using.h\"\n\
                 int from_a() { return kept() + moved(); }\n",
            ),
            ("b.cpp", "#include \"using.h\"\nint from_b() { return moved(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert!(
        added(
            &patch,
            &[
                "namespace acme { inline int moved() { return 2; } }",
                "namespace acme { inline int independent() { return 3; } }",
                "using namespace ::acme; using namespace ::acme;",
            ],
        ),
        "{patch}",
    );
    assert!(patch.contains("return legacy::kept() + moved();"), "{patch}");
    assert_eq!(
        lost_directives("projected-old-leg-header", &report, &patch),
        ["<using_directive legacy>", "<using_directive acme (the part the rule moves)>"]
    );
}

/// Boundary: a kept follower whose target is spelled by a macro has no site to
/// write it from the root at, so its walk demotes the pair as before and verify
/// reports the first directive's nomination; the image compiles.
#[test]
fn wp361_kept_follower_spelled_by_a_macro_demotes_the_pair() {
    let (patch, report, summary) = wp343_run_summary(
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
    // WP-492: the ambiguity forces per-use requalification. Both the
    // publication pass and the standalone comparison see the clear pair.
    assert!(patch.contains("return ::acme::owned_fn() + dep_anchor() + stays_yaml();"), "{patch}");
    let rounds = summary.get("rounds").unwrap().as_array().unwrap();
    let gate = rounds[0].get("publication").unwrap();
    assert_eq!(get_u64(gate, "nomination_only"), Some(0), "{gate:?}");
    assert_eq!(get_u64(gate, "unverified"), Some(0), "{gate:?}");
    let rows = report.get("verified_by_outcome").unwrap().as_array().unwrap();
    assert_eq!(rows.len(), 1);
    let sites = rows[0].get("nominations").unwrap().as_array().unwrap();
    assert_eq!(sites.len(), 1);
    assert_eq!(get_u64(&sites[0], "line"), Some(3));
    assert_eq!(get_u64(&sites[0], "witnesses"), Some(0));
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
/// [`wp361_header_follower_bound_elsewhere_by_another_includer_is_a_conflict`] with
/// twelve more movers in `legacy`, which add no cause.
#[test]
fn wp361_foreign_contest_with_many_movers_is_a_conflict() {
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
    assert_eq!(
        wp343_refused("foreign-many", &files, &["a.cpp", "b.cpp", "c.cpp"]),
        ["sema_no_member uses.h:1"]
    );
}

/// Review 1 (F1): the same with `b.cpp` binding `yaml` to `legacy::inner::yaml`,
/// a namespace inside the rule's. The directive is written from the root and
/// `b.cpp` qualifies its name.
#[test]
fn wp361_inner_contest_with_many_movers_moves() {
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
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert!(patch.contains("+using namespace ::legacy::yaml;"), "{patch}");
    assert!(patch.contains("+namespace acme {\n int m0() {"), "{patch}");
}

/// Review 1 (F1): WP-351's header pair that one includer withholds for its
/// class-type conversion declarator, with more movers in `legacy` than the pair's
/// subjects (`wp351_header_pair_contest_with_many_movers_is_a_conflict`'s fixture
/// and a third unit).
#[test]
fn wp361_header_pair_contest_with_many_movers_is_a_conflict() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Delta { int v; }; struct Big { int v; operator Delta() const; };\n}\n}\n";
    let mut own = String::from(
        "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
         namespace detail {\n#define OWN_DETAIL 1\nint moving_detail(); }\n",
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
        detail::Big::operator Delta() const { return Delta{v}; }\n\
        int user() { return owned_fn() + dep_anchor() + moving_detail() + static_cast<Delta>(Big{1}).v; }\n";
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
    assert_eq!(
        wp343_refused("many-movers", &files, &["a.cpp", "b.cpp", "c.cpp"]),
        ["sema_ambiguous_reference a.cpp:3"]
    );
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
    let (code, said) = wp343_migrate(&root, "c++20", files, tus, None, extra);
    assert_eq!(code, 0, "{tag}: migrate run: {said}");
    let src = root.join("src");
    let dep = src.join("dep");
    let clangxx = oracle::oracle();
    let cdb = src.join("compile_commands.json");
    let migrate_store = root.join("migrate-store");
    let verify_store = root.join("verify-store");
    let (patch, vfs, decl, summary, report) = (
        root.join("final.patch"),
        root.join("vfs.json"),
        root.join("declared.decl"),
        root.join("summary.json"),
        root.join("verify-report.json"),
    );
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

/// Review 2's attack shapes: the run publishes, Clang accepts every post-image, and
/// verify either verifies it or reports only a dropped nomination (`dropped`).
/// Returns the patch.
fn assert_fallback_run(tag: &str, files: &[(&str, &str)], tus: &[&str], dropped: bool) -> String {
    let (patch, report) = assert_moves_all(tag, files, tus);
    if dropped {
        assert_dropped_nomination(tag, &report, &patch);
    } else {
        wp343_verified(tag, &report, &patch);
    }
    patch
}

/// The one pass moves everything, and Clang accepts each unit of the image. The
/// patch and the report of `slip verify`.
fn assert_moves_all(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (String, Value) {
    let (patch, report, summary, clang) = wp361_run_soft(tag, files, tus, &[]);
    let shown = format!("{tag}\n{summary:?}\n--- report {report:?}\n--- patch\n{patch}");
    assert!(clang.is_empty(), "clang rejects a post-image: {clang:?}\n{shown}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{shown}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{shown}");
    (patch, report)
}

/// Review 2 (F3): shape (a) in `a.cpp`'s own text, and `b.cpp` includes `a.cpp`.
/// Both includers write the follower from the root, so nothing is contested:
/// `owned_fn` moves, and verify accepts.
#[test]
fn wp361_main_file_follower_included_by_another_unit() {
    let a = "#include \"own.h\"\nusing namespace legacy;\nusing namespace yaml;\n\
             namespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n";
    let patch = assert_fallback_run(
        "incl-a",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("a.cpp", a),
            ("b.cpp", "#include \"a.cpp\"\nint user2() { return user() + stays_yaml(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
        false,
    );
    assert!(added(&patch, &["using namespace ::legacy::yaml;"]), "{patch}");
    assert!(patch.contains("+namespace acme { int owned_fn() { return 1; } }"), "{patch}");
}

/// Review 2 (F3): shape (b), a block directive in a function that stays, in
/// `a.cpp`'s own text, and `b.cpp` includes `a.cpp`.
#[test]
fn wp361_main_file_block_directive_included_by_another_unit() {
    let a = "#include \"own.h\"\nusing namespace legacy;\nusing namespace legacy::sys;\n\
             namespace legacy { int owned_fn() { return 1; } \
             namespace sys { namespace fs { int moving_fs() { return 3; } } } }\n\
             namespace { struct W { int f() { using namespace sys::fs; \
             return stays_fs() + moving_fs(); } }; }\n\
             int user() { return owned_fn() + dep_anchor() + stays_sys() + W().f(); }\n";
    let patch = assert_fallback_run(
        "incl-b",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_FS),
            ("a.cpp", a),
            ("b.cpp", "#include \"a.cpp\"\nint user2() { return user(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
        false,
    );
    assert!(patch.contains("using namespace ::legacy::sys::fs;"), "{patch}");
    assert!(patch.contains("namespace acme"), "{patch}");
}

/// Review 2 (F5): shape (a) in a header with one includer. Nothing can contest
/// it, so it is written from the root as in a main file, and verify accepts.
#[test]
fn wp361_header_follower_single_includer() {
    let patch = assert_fallback_run(
        "hdr-one",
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
                 int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
            ),
        ],
        &["a.cpp"],
        false,
    );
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
/// pair, and `c.cpp`'s twelve more movers move too.
#[test]
fn wp361_shared_root_directive_followers_in_main_and_header() {
    let (own, defs) = many(OWN_YAML, 12);
    let mut files = shared_root_files(&own, "#pragma once\nusing namespace yaml;\n");
    files.push(("c.cpp", defs.as_str()));
    let patch = assert_fallback_run("shared-root", &files, &["a.cpp", "b.cpp", "c.cpp"], false);
    assert!(patch.contains("+namespace acme {\n int m0() {"), "{patch}");
    assert!(added(&patch, &["using namespace legacy; using namespace ::acme;"]), "{patch}");
}

/// Review 2 (F4): the same with no extra movers.
#[test]
fn wp361_shared_root_directive_followers_in_main_and_header_small() {
    let files = shared_root_files(OWN_YAML, "#pragma once\nusing namespace yaml;\n");
    let patch = assert_fallback_run("shared-root-small", &files, &["a.cpp", "b.cpp"], false);
    assert!(added(&patch, &["using namespace legacy; using namespace ::acme;"]), "{patch}");
}

/// Review 2 (F4), the demoting includer: `b.cpp`'s follower is spelled by a macro,
/// so `b.cpp` keeps its text. Under `uses.h`'s pair, which `a.cpp` writes, that
/// follower is ambiguous.
#[test]
fn wp361_demoted_pair_in_a_shared_header_is_a_conflict() {
    let files = shared_root_files(
        OWN_YAML,
        "#pragma once\n#define YAML_NS yaml\nusing namespace YAML_NS;\n",
    );
    assert_eq!(
        wp343_refused("shared-demote", &files, &["a.cpp", "b.cpp"]),
        ["sema_ambiguous_reference fol.h:2"]
    );
}

/// The patch line of `owned_fn`'s definition moving. Review 3 (F6): in each
/// fixture below, the round in which the fallback set grows takes none of its
/// pins, so `owned_fn` moves as on main.
const MOVES: &str = "+namespace acme { int owned_fn() { return 1; } }";

/// Review 3: `a.cpp`'s own follower `using namespace yaml;`, which `a.cpp`
/// writes from the root, and `b.cpp` includes `a.cpp` where `yaml` names `::yaml`
/// (a unity-style include that skips `a.cpp`'s `using namespace legacy;`). `b.cpp`
/// qualifies its name, and `owned_fn` moves.
#[test]
fn wp361_main_file_follower_read_otherwise_by_an_includer() {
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
    let (patch, report) = assert_moves_all("incl-contest", &files, &["a.cpp", "b.cpp"]);
    // `b.cpp` no longer nominates `::yaml` through `a.cpp`, and writes `yaml::b_yaml()`.
    assert_eq!(
        lost_directives("incl-contest", &report, &patch),
        ["<using_directive yaml>", "<using_directive legacy::yaml>"]
    );
    assert!(patch.contains("+int user2() { return yaml::b_yaml(); }"), "{patch}");
    assert!(patch.contains(MOVES), "{patch}");
}

/// Review 3 (F6, probe 1): `a.cpp` holds the root directive, its follower and a
/// use of the mover `owned_fn`; `b.cpp` includes `a.cpp` and adds a follower
/// spelled by a macro, which the pair that `a.cpp` writes makes ambiguous.
#[test]
fn wp361_main_file_pair_demoted_by_an_includer_is_a_conflict() {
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
    assert_eq!(
        wp343_refused("incl-demote", &files, &["a.cpp", "b.cpp"]),
        ["sema_ambiguous_reference b.cpp:2"]
    );
}

/// The same with twelve more movers in `c.cpp`.
#[test]
fn wp361_main_file_pair_demoted_by_an_includer_with_many_movers_is_a_conflict() {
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
    assert_eq!(
        wp343_refused("incl-demote-many", &files, &["a.cpp", "b.cpp", "c.cpp"]),
        ["sema_ambiguous_reference b.cpp:2"]
    );
}

/// Review 3: three includers of `uses.h`'s root directive: `a.cpp` roots its own
/// follower, `b.cpp` has one spelled by a macro in `fol.h`, which the pair makes
/// ambiguous, and `c.cpp` roots a header follower (`fol2.h`); twelve more movers in
/// `d.cpp`.
#[test]
fn wp361_three_includers_one_demotes_is_a_conflict() {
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
    assert_eq!(
        wp343_refused("three", &files, &["a.cpp", "b.cpp", "c.cpp", "d.cpp"]),
        ["sema_ambiguous_reference fol.h:2"]
    );
}

/// Review 3 (F6, probe 2): `uses.h` holds the root directive and an inline
/// function that calls the mover `owned_fn`. `a.cpp` roots its follower and writes
/// the pair; the follower of `b.cpp` is spelled by a macro in `fol.h`, and the pair
/// makes it ambiguous. Twelve more movers in `c.cpp`.
#[test]
fn wp361_shared_use_under_a_demoted_pair_is_a_conflict() {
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
    assert_eq!(
        wp343_refused("shared-use", &files, &["a.cpp", "b.cpp", "c.cpp"]),
        ["sema_ambiguous_reference fol.h:2"]
    );
}

/// Review 3's ruling B: the fixture of
/// `wp351_contested_header_target_is_a_conflict` with twelve more movers in
/// `legacy::sys`, which add no cause.
#[test]
fn wp361_contested_header_target_with_many_movers_is_a_conflict() {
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
    assert_eq!(
        wp343_refused("bounded", &files, &["a.cpp", "b.cpp", "c.cpp"]),
        ["parse_expected_namespace_name uses.h:2", "sema_ambiguous_reference uses.h:3"]
    );
}

/// Review 4 (F7), spec "The run ends" (`spec/landed/migrate/WP-361.md`): a
/// round that grows the fallback set does not count toward `--max-rounds`.
/// WP-351's contested header target under `--max-rounds 2`: its first round
/// grows the set by two and takes no pin, the second pins `moving_sys`,
/// and the third completes. Only the last two count. A test of the old loop.
#[test]
fn wp361_growth_rounds_do_not_count_toward_the_round_limit() {
    let (patch, _, summary, clang) = wp351_relative_directive::contested_header_target_run();
    let shown = format!("{summary:?}\n--- patch\n{patch}");
    assert!(clang.is_empty(), "clang rejects a post-image: {clang:?}\n{shown}");
    assert_eq!(get_u64(summary, "max_rounds"), Some(2), "{shown}");
    assert_eq!(get_str(summary, "plan_state"), Some("complete"), "{shown}");
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{shown}");
    assert_eq!(get_u64(summary, "rounds_run"), Some(3), "{shown}");
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!("{shown}") };
    let per_round =
        |key: &str| -> Vec<u64> { rounds.iter().map(|r| get_u64(r, key).unwrap_or(0)).collect() };
    assert_eq!(per_round("fallback_added"), [2, 0, 0], "{shown}");
    assert_eq!(per_round("pins_added"), [0, 1, 0], "{shown}");
    assert_eq!(pin_none_sites(summary), 0, "{shown}");
    assert!(
        patch.contains(
            "} namespace legacy { namespace sys { int moving_sys() { return 2; } } } namespace acme"
        ),
        "{patch}"
    );
}

/// F9: `b.cpp` and `c.cpp` include the stayers after the directives. The target
/// written from the root names no namespace there, so nothing is published.
/// `b.cpp` uses the mover only, and `c.cpp` the stayer too.
#[test]
fn wp361_stayers_opened_after_the_directives_refuse_the_edit() {
    let later = "#include \"own.h\"\n#include \"uses.h\"\n#include \"dep/keep.h\"\n";
    // `b.cpp` uses the mover `moving_sys` only, and `c.cpp` the stayer too.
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
    assert_eq!(
        wp343_refused("late-stayers", &files, &["a.cpp", "b.cpp", "c.cpp"]),
        ["parse_expected_namespace_name uses.h:2", "sema_no_member uses.h:3"]
    );
}
