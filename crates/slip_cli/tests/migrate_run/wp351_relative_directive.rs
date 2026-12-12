//! WP-351 (`spec/landed/migrate/WP-351.md`): a paired directive whose target is
//! written relative to another directive (`using namespace legacy;` then `using
//! namespace sys;`, `sys` found through the first) is written from the global
//! namespace and paired, so every nomination is kept. Each fixture runs end to end
//! with real `clang++` on every post-image and `slip verify` on every edited
//! observer ([`wp343_run`]); `static_assert`s on return types make a lookup that
//! resolves differently in the image a Clang rejection.
use super::wp361_dir_residue::{SoftRun, wp361_run_soft};
use super::*;

/// The read-only part of `legacy`, `legacy::sys` and `legacy::sys::fs` that stays.
const DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\n\
    namespace sys {\nint stays_sys();\nnamespace fs { int stays_fs(); }\n}\n}\n";

/// The owned part of `legacy` and `legacy::sys` that moves.
const OWN: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
    namespace sys { int moving_sys(); }\n}\n";

/// The definitions of [`OWN`]'s movers.
const DEFS: &str = "namespace legacy { int owned_fn() { return 1; } namespace sys { int moving_sys() { return 2; } } }\n";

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

/// The review's repro (`lib/Support` shape: `CommandLine.cpp`, `Process.cpp`, ...): a
/// translation-unit directive followed by a directive whose target is written
/// relative to it. Both nominees keep a part on each side. The follower's target
/// is written from the global namespace (Kiln's nominee: `legacy::sys`), so it no
/// longer follows the first directive's image, and both are paired.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp351_relative_directive_after_a_tu_directive_is_written_from_the_root() {
    let (patch, report, summary) = wp343_run_summary(
        "relative",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN),
            (
                "a.cpp",
                &format!(
                    "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n{DEFS}\
                     int user() {{ return owned_fn() + dep_anchor() + stays_sys() + moving_sys(); }}\n"
                ),
            ),
        ],
        &["a.cpp"],
    );
    if held_by_kiln("relative", &summary, WP5160) {
        return;
    }
    assert!(
        patch.contains("\n-using namespace legacy;\n-using namespace sys;\n")
            && added(
                &patch,
                &[
                    "using namespace legacy; using namespace ::acme;",
                    "using namespace ::legacy::sys; using namespace ::acme::sys;",
                ]
            ),
        "{patch}"
    );
    // Every use through the directives is served by the pairs.
    assert!(
        patch.contains(
            " int user() { return owned_fn() + dep_anchor() + stays_sys() + moving_sys(); }"
        ),
        "{patch}"
    );
    wp343_verified("relative", &report, &patch);
}

/// A nested relative target (`using namespace sys::fs;` found through `legacy`),
/// whose nominee `legacy::sys::fs` keeps a part on each side: the whole name is
/// written from the global namespace.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp351_nested_relative_target_is_written_from_the_root() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys { namespace fs { int moving_fs(); } }\n}\n";
    let (patch, report, summary) = wp343_run_summary(
        "nested",
        &[
            ("dep/keep.h", DEP),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys::fs;\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 namespace sys { namespace fs { int moving_fs() { return 3; } } } }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_fs() + moving_fs(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    if held_by_kiln("nested", &summary, WP5160) {
        return;
    }
    assert!(
        added(
            &patch,
            &[
                "using namespace legacy; using namespace ::acme;",
                "using namespace ::legacy::sys::fs; using namespace ::acme::sys::fs;",
            ]
        ),
        "{patch}"
    );
    wp343_verified("nested", &report, &patch);
}

/// Both directives in a header: written once for the file, over both includers
/// (one defines the movers, one only uses stayers).
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp351_relative_directive_in_a_header_is_written_for_every_includer() {
    let (patch, report, summary) = wp343_run_summary(
        "header",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN),
            (
                "uses.h",
                "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n",
            ),
            (
                "a.cpp",
                &format!(
                    "#include \"uses.h\"\n{DEFS}\
                     int user() {{ return owned_fn() + stays_sys() + moving_sys(); }}\n"
                ),
            ),
            ("b.cpp", "#include \"uses.h\"\nint user2() { return dep_anchor() + stays_sys(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
    if held_by_kiln("header", &summary, WP5160) {
        return;
    }
    assert!(
        patch.contains(
            "--- uses.h\n+++ uses.h\n@@ -1,4 +1,4 @@\n #pragma once\n #include \"own.h\"\n\
             -using namespace legacy;\n-using namespace sys;\n\
             +using namespace legacy; using namespace ::acme;\n\
             +using namespace ::legacy::sys; using namespace ::acme::sys;\n"
        ),
        "{patch}"
    );
    wp343_verified("header", &report, &patch);
}

/// A chain of three directives, each found through the one before it: every
/// follower is written from the global namespace and paired.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp351_chain_of_three_relative_directives() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys { int moving_sys(); namespace fs { int moving_fs(); } }\n}\n";
    let (patch, report, summary) = wp343_run_summary(
        "chain",
        &[
            ("dep/keep.h", DEP),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n\
                 using namespace fs;\n\
                 namespace legacy { int owned_fn() { return 1; } namespace sys { \
                 int moving_sys() { return 2; } namespace fs { int moving_fs() { return 3; } } } }\n\
                 int user() { return owned_fn() + stays_sys() + moving_sys() + stays_fs() + \
                 moving_fs(); }\n",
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
                "using namespace ::legacy::sys::fs; using namespace ::acme::sys::fs;",
            ]
        ),
        "{patch}"
    );
    wp343_verified("chain", &report, &patch);
}

/// A relative target whose nominee moves whole (`legacy::io` has no stayer) is
/// retargeted by the first directive's pair, not paired: kept as written, `io`
/// finds the moved `acme::io` through `using namespace ::acme;`.
#[test]
fn wp351_relative_target_moved_whole_follows_the_pair() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace io { int moving_io(); }\n}\n";
    let (patch, report) = wp343_run(
        "whole-moved",
        &[
            ("dep/keep.h", DEP),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace io;\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 namespace io { int moving_io() { return 4; } } }\n\
                 int user() { return owned_fn() + dep_anchor() + moving_io(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(!patch.contains("::legacy::io"), "{patch}");
    wp343_verified("whole-moved", &report, &patch);
}

/// A relative target whose nominee stays whole (`legacy::sys` has no mover): it
/// is not paired, and `sys` still finds `legacy::sys` alone through both of the
/// first directive's nominations.
#[test]
fn wp351_relative_target_staying_whole_is_kept() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n}\n";
    let (patch, report) = wp343_run(
        "whole-stays",
        &[
            ("dep/keep.h", DEP),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n\
                 namespace legacy { int owned_fn() { return 1; } }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_sys(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(!patch.contains("::acme::sys"), "{patch}");
    wp343_verified("whole-stays", &report, &patch);
}

/// The follower without the movers' view (the first eight members of
/// `legacy::sys` declared before it stay): at translation-unit scope its image
/// directive carries its guard (WP-343), after the target written from the root.
///
/// WP-405: held by Kiln WP-5160 (group 1): Kiln cannot nominate the
/// added directive's projected namespace (`DirectiveNomination`), so the run
/// pins `moving_sys` and `legacy::sys` stays whole.
#[test]
fn wp351_relative_directive_without_the_movers_view_is_guarded() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace sys {\n\
        int d1(); int d2(); int d3(); int d4(); int d5(); int d6(); int d7(); int d8();\n\
        int stays_sys();\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n}\n";
    let (patch, report, summary) = wp343_run_summary(
        "guarded",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 namespace sys { int moving_sys() { return 2; } } }\n\
                 int user() { return owned_fn() + stays_sys() + moving_sys(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    if pinned_by_kiln("guarded", &summary, WP5160_ADDED) {
        return;
    }
    assert!(
        added(
            &patch,
            &[
                "using namespace ::legacy::sys; namespace acme { namespace sys { } } using namespace ::acme::sys;"
            ]
        ),
        "{patch}"
    );
    wp343_verified("guarded", &report, &patch);
}

/// Review attack: lookups through the pairs resolve as before. An overload set
/// split across `legacy` (stays) and `legacy::sys` (both parts), a declaration in
/// another namespace that hides them, and a call that also finds a moving
/// overload by argument-dependent lookup; each one's return type is asserted.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp351_overloads_hiding_and_adl_through_the_pairs_resolve_as_before() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor(); char pick(char);\n\
        namespace sys {\nint stays_sys(); long pick(long); long adl(long);\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys { struct Tm {}; int adl(Tm); short pick(short); }\n}\n";
    let (patch, report, summary) = wp343_run_summary(
        "overloads",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n\
                 namespace legacy { int owned_fn() { return 1; } namespace sys { \
                 int adl(Tm) { return 2; } short pick(short) { return 3; } } }\n\
                 int user() {\n\
                 static_assert(sizeof(pick('a')) == 1);\n\
                 static_assert(sizeof(pick(1L)) == sizeof(long));\n\
                 static_assert(sizeof(pick(short(1))) == sizeof(short));\n\
                 static_assert(sizeof(adl(Tm{})) == sizeof(int));\n\
                 static_assert(sizeof(adl(1L)) == sizeof(long));\n\
                 return owned_fn() + stays_sys() + adl(Tm{});\n}\n\
                 namespace other {\nlong long pick(double);\n\
                 int hidden() { static_assert(sizeof(pick('a')) == sizeof(long long)); \
                 return dep_anchor(); }\n}\n",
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
            &[
                "using namespace legacy; using namespace ::acme;",
                "using namespace ::legacy::sys; using namespace ::acme::sys;",
            ]
        ),
        "{patch}"
    );
    wp343_verified("overloads", &report, &patch);
}

/// Review attack: a name that would bind elsewhere. The written `sys::` of a use
/// finds `legacy::sys` alone before; in the image the first directive's pair
/// makes `sys` find `acme::sys` too, so each such use is written toward its
/// entity. And a follower in another namespace that declares its own `legacy`:
/// its target is written from the global namespace, never as `legacy::sys`
/// (which would find `other::legacy::sys` there).
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp351_relative_name_that_would_bind_elsewhere_is_written_exactly() {
    let (patch, report, summary) = wp343_run_summary(
        "elsewhere",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN),
            (
                "a.cpp",
                &format!(
                    "#include \"own.h\"\n\
                     namespace other {{ namespace legacy {{ namespace sys {{ char stays_sys(); }} }} }}\n\
                     using namespace legacy;\n{DEFS}\
                     int user() {{ return sys::stays_sys() + sys::moving_sys(); }}\n\
                     namespace other {{\nusing namespace sys;\n\
                     int inner() {{ static_assert(sizeof(stays_sys()) == sizeof(int)); \
                     return stays_sys() + moving_sys() + owned_fn(); }}\n}}\n"
                ),
            ),
        ],
        &["a.cpp"],
    );
    if held_by_kiln("elsewhere", &summary, WP5160) {
        return;
    }
    assert!(
        added(&patch, &["using namespace ::legacy::sys; using namespace ::acme::sys;"]),
        "{patch}"
    );
    assert!(!patch.contains("+int user() { return sys::"), "{patch}");
    wp343_verified("elsewhere", &report, &patch);
}

/// A relative target P0 cannot write (spelled by a macro) is kept as written,
/// and so is the first directive (its pair would make `sys` find both parts):
/// WP-343's behaviour, verify reports the dropped nominations. Clang accepts
/// the image.
#[test]
fn wp351_relative_target_spelled_by_a_macro_is_kept() {
    let (patch, report) = wp343_run(
        "macro",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN),
            (
                "a.cpp",
                &format!(
                    "#include \"own.h\"\n#define SYS sys\nusing namespace legacy;\n\
                     using namespace SYS;\n{DEFS}\
                     int user() {{ return owned_fn() + dep_anchor() + stays_sys() + moving_sys(); }}\n"
                ),
            ),
        ],
        &["a.cpp"],
    );
    assert!(!patch.contains("using namespace ::"), "{patch}");
    assert_eq!(get_str(&report, "verdict"), Some("not_verified"), "{patch}");
}

/// A target that ends in a namespace alias (`using namespace ls;`, `ls` naming
/// `legacy::sys`) is not written from the root: its terminal does not find the
/// nominee itself, so spelling it toward the nominee's holder would name the
/// alias there. It is kept as written (WP-343's behaviour), and Clang accepts
/// the image.
#[test]
fn wp351_relative_target_through_an_alias_is_kept() {
    let (patch, _report) = wp343_run(
        "alias",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN),
            (
                "a.cpp",
                &format!(
                    "#include \"own.h\"\nusing namespace legacy;\nnamespace ls = sys;\n\
                     using namespace ls;\n{DEFS}\
                     int user() {{ return owned_fn() + dep_anchor() + stays_sys() + moving_sys(); }}\n"
                ),
            ),
        ],
        &["a.cpp"],
    );
    assert!(!patch.contains("using namespace ::legacy"), "{patch}");
    assert!(patch.contains("\n using namespace ls;\n"), "{patch}");
}

/// Both directives in a header whose second includer sees only the moving part
/// of `legacy::sys` before them (it does not include the read-only header): there
/// the image declares no stayers' opening of the nominee to write the target
/// toward, so that observer keeps the follower as written while the first writes
/// it from the root. The header's site is contested, and its claim pins the
/// pair's subjects (the movers U1 keyed), so the next round converges with the
/// mover kept in place. Before, the pin named the directive and the namespace,
/// which the fold knows as no unit, and the run stopped (`unit_unknown`). On main
/// the header's images did not compile (`legacy` is undeclared in `b.cpp`'s, `sys`
/// is ambiguous in `a.cpp`'s).
///
/// WP-361: `a.cpp` writes `using namespace sys;` from the root and `b.cpp` keeps
/// it, so the first round's contests add it to the directive fallback set, and
/// that round takes no pin (not even the pair contest's). The second round
/// adds `using namespace legacy;` (`b.cpp` demotes its pair, `a.cpp` writes it).
/// Both fall back, and in `b.cpp`'s image neither nominee has a stayers'
/// opening (`b.cpp` sees only the moving part of `legacy`): kept as written,
/// both would name namespaces the image no longer declares. So `b.cpp` refuses at
/// the inner directive, `using namespace sys;` (whose stayers' opening is one of
/// `legacy` too), pinning its pair's subject `moving_sys`: the third round takes
/// that one pin, and the fourth completes with `moving_sys` in place.
///
/// The run is under `--max-rounds 2` and shared with WP-361's
/// `wp361_growth_rounds_do_not_count_toward_the_round_limit` (review 4, F7):
/// the two rounds that grow the set do not count toward the limit, so all four
/// fit ([`contested_header_target_run`]).
#[test]
fn wp351_contested_header_target_pins_the_pair_subjects() {
    let (patch, report, summary, clang) = contested_header_target_run();
    assert!(clang.is_empty(), "clang rejects a post-image: {clang:?}\n{patch}");
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!("{summary:?}") };
    let per_round =
        |key: &str| -> Vec<u64> { rounds.iter().map(|r| get_u64(r, key).unwrap_or(0)).collect() };
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(per_round("fallback_added"), [1, 1, 0, 0], "{summary:?}");
    assert_eq!(per_round("pins_added"), [0, 0, 1, 0], "{summary:?}");
    // The refusal at the fallen directive whose nominee the image lacks: one
    // site, and the third round's one pin is its pair's subject.
    assert_eq!(round_sites(summary, 3, "directive_visibility_unknown"), 1, "{summary:?}");
    assert_eq!(round_sites(summary, 3, "contested"), 0, "{summary:?}");
    assert_eq!(get_u64(summary, "pins_added"), Some(1), "{summary:?}");
    assert!(
        get_field(&rounds[2], "pin_none_by_reason")
            .is_none_or(|m| matches!(m, Value::Object(v) if v.is_empty())),
        "{summary:?}"
    );
    assert!(!patch.contains("--- uses.h"), "{patch}");
    assert!(
        patch.contains("}} namespace legacy { namespace sys { int moving_sys() { return 2; } }}"),
        "{patch}"
    );
    // Both images compile (above); the header's first directive stays
    // unpaired (WP-343's decision), and verify reports only its nomination.
    let Some(Value::Array(groups)) = get_field(get_field(report, "findings").unwrap(), "groups")
    else {
        panic!("{report:?}")
    };
    let names: Vec<_> = groups.iter().filter_map(|g| get_str(g, "name")).collect();
    assert_eq!(
        names,
        [
            "<using_directive legacy>",
            "<using_directive legacy (the part the rule leaves)>",
            "<using_directive legacy (the part the rule moves)>",
        ],
        "{patch}"
    );
}

/// WP-351's contested header target ([`wp351_contested_header_target_pins_the_pair_subjects`]),
/// run once under `--max-rounds 2` with Clang on both images and verify on the
/// edited observers, for that test and WP-361's review 4 F7 test, which reads
/// the same run.
pub(super) fn contested_header_target_run() -> &'static SoftRun {
    static RUN: std::sync::OnceLock<SoftRun> = std::sync::OnceLock::new();
    RUN.get_or_init(|| {
        let own = "#pragma once\nnamespace legacy {\nint owned_fn();\n\
            namespace sys { int moving_sys(); }\n}\n";
        let a = format!(
            "#include \"dep/keep.h\"\n#include \"own.h\"\n#include \"uses.h\"\n{DEFS}\
             int user() {{ return owned_fn() + stays_sys() + moving_sys(); }}\n"
        );
        wp361_run_soft(
            "header-contested",
            &[
                ("dep/keep.h", DEP),
                ("own.h", own),
                ("uses.h", "#pragma once\nusing namespace legacy;\nusing namespace sys;\n"),
                ("a.cpp", &a),
                (
                    "b.cpp",
                    "#include \"own.h\"\n#include \"uses.h\"\nint user2() { return moving_sys(); }\n",
                ),
            ],
            &["a.cpp", "b.cpp"],
            &["--max-rounds", "2"],
        )
    })
}

/// The convergence review's repro, reduced from `SlowDynamicAPInt.cpp`: once the
/// first directive is paired, `detail` would find both `legacy::detail` and
/// `acme::detail`, so a stayer's declarator written through it would be
/// respelled from the root, which Kiln does not certify for a class member's
/// operator with a class return type (`declarator_placement_unknown`). Pinning
/// the pair's subjects cannot cure it (a pair stands while its nominee keeps a
/// movers' part), so every round pinned more movers and the run never converged.
/// The pair is not written instead: the declarator is kept, the follower is
/// still paired, and the first round's plan is accepted. WP-405: the follower's
/// target is kept as written, which Kiln certifies in the plan's projection
/// (with the first directive unpaired, `detail` finds only `legacy::detail`);
/// before, Slip wrote it from the root.
///
/// The repro's own declarator, a namespace-scope `Big detail::operator+`, is
/// certified in its parenthesized rooted form since Kiln WP-4963
/// (`wp351_namespace_operator_declarator_through_a_pair_is_rooted`); a class
/// member's operator keeps the unrooted form only.
#[test]
fn wp351_uncertified_declarator_through_a_pair_unpairs_it() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; Big operator+(long b) const; };\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace detail { int moving_detail(); }\n}\n";
    let (patch, report, summary) = wp343_run_summary(
        "uncertified-declarator",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 namespace detail { int moving_detail() { return 2; } } }\n\
                 Big detail::Big::operator+(long b) const { return Big{v + int(b)}; }\n\
                 int user() { return owned_fn() + dep_anchor() + moving_detail() + (Big{1} + 2).v; }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(
        patch.contains("\n using namespace legacy;\n-using namespace detail;\n")
            && added(&patch, &["using namespace detail; using namespace ::acme::detail;"])
            && !patch.contains("using namespace ::acme;\n"),
        "{patch}"
    );
    assert!(
        !patch.contains("-Big detail::Big::operator+")
            || patch.contains("\n+Big detail::Big::operator+(long b) const"),
        "{patch}"
    );
    // Converged in the first round, every surveyed proposal emitted.
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    // The first directive keeps only the stayers' part, as WP-343 keeps an
    // unpaired directive: verify reports that nomination and nothing else.
    let Some(Value::Array(groups)) = get_field(get_field(&report, "findings").unwrap(), "groups")
    else {
        panic!("{report:?}")
    };
    let names: Vec<_> = groups.iter().filter_map(|g| get_str(g, "name")).collect();
    assert!(names.iter().all(|n| n.starts_with("<using_directive legacy")), "{names:?}\n{patch}");
}

/// Kiln WP-4963 (the convergence review's repro as written): a namespace-scope
/// operator declarator `Big detail::operator+` through the pair is certified in
/// its parenthesized rooted form, so the pair is written, the declarator names
/// `::legacy::detail::operator+` from the root, and the first round verifies.
/// Before WP-4963 it unpaired the directive as the member operator above does.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp351_namespace_operator_declarator_through_a_pair_is_rooted() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; };\nBig operator+(const Big &a, long b);\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace detail { int moving_detail(); }\n}\n";
    let (patch, report, summary) = wp343_run_summary(
        "rooted-operator-declarator",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 namespace detail { int moving_detail() { return 2; } } }\n\
                 Big detail::operator+(const Big &a, long b) { return Big{a.v + int(b)}; }\n\
                 int user() { return owned_fn() + dep_anchor() + moving_detail() + (Big{1} + 2).v; }\n",
            ),
        ],
        &["a.cpp"],
    );
    if held_by_kiln("rooted-operator-declarator", &summary, WP5160) {
        return;
    }
    assert!(
        patch.contains("\n-using namespace legacy;\n-using namespace detail;\n")
            && added(
                &patch,
                &[
                    "using namespace legacy; using namespace ::acme;",
                    "using namespace ::legacy::detail; using namespace ::acme::detail;"
                ]
            ),
        "{patch}"
    );
    assert!(
        patch.contains("\n+Big (::legacy::detail::operator+)(const Big &a, long b) {"),
        "{patch}"
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    wp343_verified("rooted-operator-declarator", &report, &patch);
}

/// Kiln WP-4963, header shape: both includers of `uses.h` define a namespace-scope
/// operator through its pair (the overloads `operator+(const Big &, long)` and
/// `operator+(const Big &, int)`). Each declarator is certified rooted, so no
/// includer unpairs the header's pair: `uses.h` gets the pair and the rooted
/// follower, each declarator is written `Big (::legacy::detail::operator+)`, and
/// the first round verifies. Before WP-4963 every includer unpaired it
/// (`wp351_header_pair_unpaired_by_every_includer_is_kept`'s shape).
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp351_header_namespace_operator_declarators_are_rooted_in_every_includer() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; };\nBig operator+(const Big &a, long b);\n\
        Big operator+(const Big &a, int b);\n}\n}\n";
    let a = "#include \"uses.h\"\nnamespace legacy { int owned_fn() { return 1; } \
        namespace detail { int moving_detail() { return 2; } } }\n\
        Big detail::operator+(const Big &a, long b) { return Big{a.v + int(b)}; }\n\
        int user() { return owned_fn() + dep_anchor() + moving_detail() + (Big{1} + 2L).v; }\n";
    let b = "#include \"uses.h\"\nBig detail::operator+(const Big &a, int b) { return Big{a.v + b}; }\n\
             int user2() { return owned_fn() + moving_detail() + (Big{1} + 2).v; }\n";
    let files =
        [("dep/keep.h", dep), ("own.h", HDR_OWN), ("uses.h", HDR_USES), ("a.cpp", a), ("b.cpp", b)];
    let (patch, report, summary) =
        wp343_run_summary("hdr-rooted-operators", &files, &["a.cpp", "b.cpp"]);
    if held_by_kiln("hdr-rooted-operators", &summary, WP5160) {
        return;
    }
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(round_sites(&summary, 1, "contested"), 0, "{summary:?}");
    assert!(
        added(
            &patch,
            &[
                "using namespace legacy; using namespace ::acme;",
                "using namespace ::legacy::detail; using namespace ::acme::detail;"
            ]
        ),
        "{patch}"
    );
    assert!(
        patch.contains("\n+Big (::legacy::detail::operator+)(const Big &a, long b) {")
            && patch.contains("\n+Big (::legacy::detail::operator+)(const Big &a, int b) {"),
        "{patch}"
    );
    wp343_verified("hdr-rooted-operators", &report, &patch);
}

/// The header shape of the convergence rule: both directives in `uses.h`, the
/// stayer's member operator declarator `Big detail::Big::operator+` that Kiln does
/// not certify through `legacy`'s pair in `a.cpp` only.
const HDR_DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
    struct Big { int v; Big operator+(long b) const; };\n}\n}\n";
const HDR_OWN: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
    namespace detail { int moving_detail(); }\n}\n";
const HDR_USES: &str =
    "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n";
const HDR_DEFS: &str = "namespace legacy { int owned_fn() { return 1; } \
    namespace detail { int moving_detail() { return 2; } } }\n";
const HDR_OPERATOR: &str = "Big detail::Big::operator+(long b) const { return Big{v + int(b)}; }\n";
const HDR_B: &str =
    "#include \"uses.h\"\nint user2() { return owned_fn() + moving_detail() + dep_anchor(); }\n";

fn hdr_a(include: &str) -> String {
    format!(
        "{include}{HDR_DEFS}{HDR_OPERATOR}\
         int user() {{ return owned_fn() + dep_anchor() + moving_detail() + (Big{{1}} + 2).v; }}\n"
    )
}

/// A round's `sites_by_reason` count.
fn round_sites(summary: &Value, round: usize, reason: &str) -> u64 {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!("{summary:?}") };
    get_field(&rounds[round - 1], "sites_by_reason").and_then(|s| get_u64(s, reason)).unwrap_or(0)
}

/// One includer unpairs the header's pair (its declarator is not certified
/// through it) and another writes it: the unpairing observer's `keep` claim at
/// the insertion site contests the other's insertion, the pair's subjects are
/// pinned, and the header gets one image (kept as written) in every includer,
/// which Clang accepts (`wp343_run_edited`), in `rounds` rounds.
fn assert_header_pair_contested(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    rounds: u64,
) -> String {
    let (patch, _, summary) = wp343_run_edited(tag, files, tus, false);
    assert_eq!(round_sites(&summary, 1, "contested"), 1, "{tag}: {summary:?}\n{patch}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(rounds), "{tag}: {summary:?}");
    assert!(!patch.contains("using namespace ::acme;"), "{tag}: {patch}");
    assert!(!patch.contains("\n-using namespace detail;"), "{tag}: {patch}");
    patch
}

/// Review 89 (F1): two includers of `uses.h`, `a.cpp` with the uncertified
/// declarator, `b.cpp` without. Before, `b.cpp` wrote the pair into the header
/// while `a.cpp`'s image relied on it not being written, and Clang rejected
/// `a.cpp` (`detail` ambiguous) in a refusal-free run.
#[test]
fn wp351_header_pair_one_includer_unpairs_is_contested() {
    let a = hdr_a("#include \"uses.h\"\n");
    let files = [
        ("dep/keep.h", HDR_DEP),
        ("own.h", HDR_OWN),
        ("uses.h", HDR_USES),
        ("a.cpp", a.as_str()),
        ("b.cpp", HDR_B),
    ];
    assert_header_pair_contested("hdr-two", &files, &["a.cpp", "b.cpp"], 2);
}

/// Three includers, the unpairing one between two that write the pair.
#[test]
fn wp351_header_pair_unpaired_by_one_of_three_includers_is_contested() {
    let a = hdr_a("#include \"uses.h\"\n");
    let c = "#include \"uses.h\"\nint user3() { return owned_fn() + dep_anchor(); }\n";
    let files = [
        ("dep/keep.h", HDR_DEP),
        ("own.h", HDR_OWN),
        ("uses.h", HDR_USES),
        ("a.cpp", a.as_str()),
        ("b.cpp", HDR_B),
        ("c.cpp", c),
    ];
    assert_header_pair_contested("hdr-three", &files, &["b.cpp", "a.cpp", "c.cpp"], 2);
}

/// The includers reach the header in different orders: `a.cpp` after the
/// read-only header, `b.cpp` after a use of `legacy` written before it.
#[test]
fn wp351_header_pair_unpaired_with_mixed_include_orders_is_contested() {
    let a = hdr_a("#include \"dep/keep.h\"\n#include \"uses.h\"\n");
    let b = "#include \"own.h\"\nint early() { return legacy::owned_fn(); }\n\
             #include \"uses.h\"\nint user2() { return owned_fn() + moving_detail() + early(); }\n";
    let files = [
        ("dep/keep.h", HDR_DEP),
        ("own.h", HDR_OWN),
        ("uses.h", HDR_USES),
        ("a.cpp", a.as_str()),
        ("b.cpp", b),
    ];
    assert_header_pair_contested("hdr-order", &files, &["b.cpp", "a.cpp"], 2);
}

/// The unpairing includer reaches the header through another header.
#[test]
fn wp351_nested_header_pair_unpaired_by_one_includer_is_contested() {
    let a = hdr_a("#include \"wrap.h\"\n");
    let files = [
        ("dep/keep.h", HDR_DEP),
        ("own.h", HDR_OWN),
        ("uses.h", HDR_USES),
        ("wrap.h", "#pragma once\n#include \"uses.h\"\nint wrapped();\n"),
        ("a.cpp", a.as_str()),
        ("b.cpp", HDR_B),
    ];
    assert_header_pair_contested("hdr-nested", &files, &["a.cpp", "b.cpp"], 2);
}

/// Only the pair's subjects are pinned: the rest of `legacy` still moves. With
/// more movers than the pair's subjects, the second round's `b.cpp` writes the
/// header's now-kept follower `using namespace detail;` from the global namespace
/// (WP-361) and keeps the pair it is found through, which `a.cpp` withholds; that
/// contest adds both directives to the directive fallback set and pins nothing,
/// and the third round completes.
#[test]
fn wp351_header_pair_contest_pins_only_the_pair_subjects() {
    let a = hdr_a("#include \"uses.h\"\n");
    let mut own = String::from(HDR_OWN.strip_suffix("}\n").unwrap());
    let mut defs = String::from("#include \"own.h\"\nnamespace legacy {\n");
    for i in 0..12 {
        writeln!(own, "int m{i}();").unwrap();
        writeln!(defs, "int m{i}() {{ return {i}; }}").unwrap();
    }
    own.push_str("}\n");
    defs.push_str("}\n");
    let files = [
        ("dep/keep.h", HDR_DEP),
        ("own.h", own.as_str()),
        ("uses.h", HDR_USES),
        ("a.cpp", a.as_str()),
        ("b.cpp", HDR_B),
        ("c.cpp", defs.as_str()),
    ];
    let patch = assert_header_pair_contested("hdr-many", &files, &["a.cpp", "b.cpp", "c.cpp"], 3);
    assert!(patch.contains("\n-namespace legacy {\n+namespace acme {\n int m0() {"), "{patch}");
    // The pinned subjects stay.
    assert!(
        patch.contains("\n+} namespace legacy { int owned_fn(); } namespace acme {\n"),
        "{patch}"
    );
    assert!(
        patch.contains("}} namespace legacy { namespace detail { int moving_detail(); }}"),
        "{patch}"
    );
}

/// Control: no includer has the uncertified declarator, so every includer
/// writes the pair and the rooted follower, and verify accepts.
///
/// WP-405: held by Kiln WP-5160 (group 1): a directive here names a
/// namespace that keeps a part on each side, and Kiln's projection refuses
/// a name through it (`QualifierUnstable`).
#[test]
fn wp351_header_pair_every_includer_writes_is_verified() {
    let a = format!(
        "#include \"uses.h\"\n{HDR_DEFS}\
         int user() {{ return owned_fn() + dep_anchor() + moving_detail() + (Big{{1}} + 2).v; }}\n"
    );
    let files = [
        ("dep/keep.h", HDR_DEP),
        ("own.h", HDR_OWN),
        ("uses.h", HDR_USES),
        ("a.cpp", a.as_str()),
        ("b.cpp", HDR_B),
    ];
    let (patch, report, summary) = wp343_run_edited("hdr-all", &files, &["a.cpp", "b.cpp"], false);
    if held_by_kiln("hdr-all", &summary, WP5160) {
        return;
    }
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert!(
        added(
            &patch,
            &[
                "using namespace legacy; using namespace ::acme;",
                "using namespace ::legacy::detail; using namespace ::acme::detail;"
            ]
        ),
        "{patch}"
    );
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{report:?}\n{patch}");
}

/// Every includer unpairs the header's pair: no insertion claims it, the
/// header keeps `using namespace legacy;` whole in one round, and verify
/// reports only that directive's nomination.
#[test]
fn wp351_header_pair_unpaired_by_every_includer_is_kept() {
    let a = hdr_a("#include \"uses.h\"\n");
    let dep = HDR_DEP.replace(
        "Big operator+(long b) const;",
        "Big operator+(long b) const; Big operator+(int b) const;",
    );
    let b = "#include \"uses.h\"\nBig detail::Big::operator+(int b) const { return Big{v + b}; }\n\
             int user2() { return owned_fn() + moving_detail(); }\n";
    let files = [
        ("dep/keep.h", dep.as_str()),
        ("own.h", HDR_OWN),
        ("uses.h", HDR_USES),
        ("a.cpp", a.as_str()),
        ("b.cpp", b),
    ];
    let (patch, report, summary) =
        wp343_run_edited("hdr-every", &files, &["a.cpp", "b.cpp"], false);
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(round_sites(&summary, 1, "contested"), 0, "{summary:?}");
    assert!(patch.contains("\n using namespace legacy;\n-using namespace detail;\n"), "{patch}");
    assert!(!patch.contains("using namespace ::acme;"), "{patch}");
    let Some(Value::Array(groups)) = get_field(get_field(&report, "findings").unwrap(), "groups")
    else {
        panic!("{report:?}")
    };
    let names: Vec<_> = groups.iter().filter_map(|g| get_str(g, "name")).collect();
    assert!(names.iter().all(|n| n.starts_with("<using_directive legacy")), "{names:?}\n{patch}");
}
