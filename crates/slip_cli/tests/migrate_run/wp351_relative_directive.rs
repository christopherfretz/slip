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

/// A W1 wrap leaves the definition in `legacy` but carries the earlier using
/// directive into `acme`. U1 has no moved part of `sys`. The relative spelling
/// would stop parsing, so the root rename must be refused before apply.
#[test]
fn moving_root_refuses_an_unwritten_relative_directive_target() {
    let header = "namespace legacy {
namespace sys { int member(); }
namespace detail { struct Unit { static const char value; }; }
}
namespace imported = ::legacy::sys;
";
    for (tag, target, refused) in [
        ("relative", "sys", true),
        ("rooted", "::legacy::sys", false),
        ("visible-alias", "imported", false),
    ] {
        let source = format!(
            "#include \"dep/keep.h\"
namespace legacy {{
using namespace {target};
const char legacy::detail::Unit::value = 'z';
int moving() {{ return 1; }}
}}
namespace legacy {{ int elsewhere() {{ return 2; }} }}
"
        );
        let (patch, _, summary) = wp343_run_summary(
            &format!("root-wrap-{tag}"),
            &[("dep/keep.h", header), ("a.cpp", &source)],
            &["a.cpp"],
        );
        let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else {
            panic!("{summary:?}");
        };
        let refusals = get_field(&rounds[0], "block_refusals").unwrap();
        assert_eq!(
            get_u64(refusals, "directive_visibility_unknown").unwrap_or(0),
            u64::from(refused)
        );
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
        assert_eq!(patch.contains("\n+namespace acme {\n"), !refused, "{patch}");
        assert!(patch.contains("+namespace acme { int elsewhere()"), "{patch}");
    }
}

/// The review's repro (`lib/Support` shape: `CommandLine.cpp`, `Process.cpp`, ...): a
/// translation-unit directive followed by a directive whose target is written
/// relative to it. Both nominees keep a part on each side. The follower's target
/// is written from the global namespace (Kiln's nominee: `legacy::sys`), so it no
/// longer follows the first directive's image, and both are paired.
#[test]
fn wp351_relative_directive_after_a_tu_directive_is_written_from_the_root() {
    let (patch, report) = wp343_run(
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
#[test]
fn wp351_nested_relative_target_is_written_from_the_root() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys { namespace fs { int moving_fs(); } }\n}\n";
    let (patch, report) = wp343_run(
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
#[test]
fn wp351_relative_directive_in_a_header_is_written_for_every_includer() {
    let (patch, report) = wp343_run(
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
#[test]
fn wp351_chain_of_three_relative_directives() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys { int moving_sys(); namespace fs { int moving_fs(); } }\n}\n";
    let (patch, report) = wp343_run(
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
#[test]
fn wp351_relative_directive_without_the_movers_view_is_guarded() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace sys {\n\
        int d1(); int d2(); int d3(); int d4(); int d5(); int d6(); int d7(); int d8();\n\
        int stays_sys();\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n}\n";
    let (patch, report) = wp343_run(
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
#[test]
fn wp351_overloads_hiding_and_adl_through_the_pairs_resolve_as_before() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor(); char pick(char);\n\
        namespace sys {\nint stays_sys(); long pick(long); long adl(long);\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys { struct Tm {}; int adl(Tm); short pick(short); }\n}\n";
    let (patch, report) = wp343_run(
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
#[test]
fn wp351_relative_name_that_would_bind_elsewhere_is_written_exactly() {
    let (patch, report) = wp343_run(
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
/// alias there. It is kept as written (WP-343's behaviour). WP-255: the alias
/// `ls` then names only the stayers' part of the split `legacy::sys`, a
/// difference on a nomination no witness clears (`revisit7/s3`): the gate
/// rejects the reader and freezes it, so the image has no edit.
#[test]
fn wp351_relative_target_through_an_alias_is_rejected_by_the_gate() {
    let (patch, _report, summary) = wp343_run_edited(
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
        false,
    );
    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else { panic!("{summary:?}") };
    let gate = get_field(&rounds[0], "publication").expect("round 1's stop was gated");
    let Some(Value::Array(rejected)) = get_field(gate, "rejected") else { panic!("{gate:?}") };
    let mains: Vec<_> = rejected.iter().filter_map(|r| get_str(r, "main")).collect();
    assert!(mains.len() == 1 && mains[0].ends_with("/a.cpp"), "{gate:?}");
    assert_eq!(get_u64(gate, "nomination_only"), Some(0), "{gate:?}");
    assert!(!patch.contains("a.cpp"), "{patch}");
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
/// `a.cpp` writes `using namespace sys;` from the root and `b.cpp` keeps it.
/// Their projected `using namespace legacy;` targets also differ. The first
/// round adds both contests to the directive fallback set and takes no pins.
/// In `b.cpp`'s image neither nominee has a stayers'
/// opening (`b.cpp` sees only the moving part of `legacy`): kept as written,
/// both would name namespaces the image no longer declares. So `b.cpp` refuses at
/// the inner directive, `using namespace sys;` (whose stayers' opening is one of
/// `legacy` too), pinning its pair's subject `moving_sys`: the second round takes
/// that one pin, and the third completes with `moving_sys` in place.
///
/// The run is under `--max-rounds 2` and shared with WP-361's
/// `wp361_growth_rounds_do_not_count_toward_the_round_limit` (review 4, F7):
/// the round that grows the fallback set does not count toward the limit, so all
/// three fit ([`contested_header_target_run`]).
#[test]
fn wp351_contested_header_target_pins_the_pair_subjects() {
    let (patch, report, summary, clang) = contested_header_target_run();
    assert!(clang.is_empty(), "clang rejects a post-image: {clang:?}\n{patch}");
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!("{summary:?}") };
    let per_round =
        |key: &str| -> Vec<u64> { rounds.iter().map(|r| get_u64(r, key).unwrap_or(0)).collect() };
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(per_round("fallback_added"), [2, 0, 0], "{summary:?}");
    assert_eq!(per_round("pins_added"), [0, 1, 0], "{summary:?}");
    // The refusal at the fallen directive whose nominee the image lacks: one
    // site, and the second round's one pin is its pair's subject.
    assert_eq!(round_sites(summary, 2, "directive_visibility_unknown"), 1, "{summary:?}");
    assert_eq!(round_sites(summary, 2, "contested"), 0, "{summary:?}");
    assert_eq!(get_u64(summary, "pins_added"), Some(1), "{summary:?}");
    assert!(
        get_field(&rounds[1], "pin_none_by_reason")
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

/// The convergence review's repro, reduced from `SlowDynamicAPInt.cpp`: pairing
/// the first directive makes `detail` find both `legacy::detail` and
/// `acme::detail`. Kiln WP-5160 certifies a member operator with the rooted
/// retained nomination. This control uses a conversion to a class type, whose
/// declarator still lacks a certificate (`ConversionTypeLookup`). Slip keeps
/// the first directive whole and writes the rooted follower in the first round.
#[test]
fn wp351_uncertified_declarator_through_a_pair_unpairs_it() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Delta { int v; }; struct Big { int v; operator Delta() const; };\n}\n}\n";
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
                 detail::Big::operator Delta() const { return Delta{v}; }\n\
                 int user() { return owned_fn() + dep_anchor() + moving_detail() + static_cast<Delta>(Big{1}).v; }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(
        patch.contains("\n using namespace legacy;\n-using namespace detail;\n")
            && added(
                &patch,
                &["using namespace ::legacy::detail; using namespace ::acme::detail;"]
            )
            && !patch.contains("using namespace ::acme;\n"),
        "{patch}"
    );
    assert!(
        !patch.contains("-detail::Big::operator Delta")
            || patch.contains("\n+detail::Big::operator Delta() const"),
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

/// The convergence review's namespace-scope operator through a pair. The
/// emitted rooted old leg satisfies WP-5160, and Kiln certifies the shorter
/// `legacy::detail::operator+` spelling in that split image. Both directives
/// are paired and the first round verifies.
#[test]
fn wp351_namespace_operator_declarator_through_a_pair_names_the_retained_namespace() {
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
    assert!(patch.contains("\n+Big legacy::detail::operator+(const Big &a, long b) {"), "{patch}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    wp343_verified("rooted-operator-declarator", &report, &patch);
}

/// Both readers agree on the rooted old leg in `uses.h`. The two operator
/// declarators each name the retained namespace and verify in the first round.
#[test]
fn wp351_header_namespace_operator_declarators_name_the_retained_namespace_in_every_includer() {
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
        patch.contains("\n+Big legacy::detail::operator+(const Big &a, long b) {")
            && patch.contains("\n+Big legacy::detail::operator+(const Big &a, int b) {"),
        "{patch}"
    );
    wp343_verified("hdr-rooted-operators", &report, &patch);
}

/// The header shape of the convergence rule: both directives in `uses.h`, the
/// stayer's class-type conversion declarator requires an unavailable
/// certificate through `legacy`'s pair in `a.cpp` only.
const HDR_DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
    struct Delta { int v; }; struct Big { int v; operator Delta() const; };\n}\n}\n";
const HDR_OWN: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
    namespace detail { int moving_detail(); }\n}\n";
const HDR_USES: &str =
    "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n";
const HDR_DEFS: &str = "namespace legacy { int owned_fn() { return 1; } \
    namespace detail { int moving_detail() { return 2; } } }\n";
const HDR_CONVERSION: &str = "detail::Big::operator Delta() const { return Delta{v}; }\n";
const HDR_B: &str =
    "#include \"uses.h\"\nint user2() { return owned_fn() + moving_detail() + dep_anchor(); }\n";

fn hdr_a(include: &str) -> String {
    format!(
        "{include}{HDR_DEFS}{HDR_CONVERSION}\
         int user() {{ return owned_fn() + dep_anchor() + moving_detail() + static_cast<Delta>(Big{{1}}).v; }}\n"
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
#[test]
fn wp351_header_pair_every_includer_writes_is_verified() {
    let a = format!(
        "#include \"uses.h\"\n{HDR_DEFS}\
         int user() {{ return owned_fn() + dep_anchor() + moving_detail() + static_cast<Delta>(Big{{1}}).v; }}\n"
    );
    let files = [
        ("dep/keep.h", HDR_DEP),
        ("own.h", HDR_OWN),
        ("uses.h", HDR_USES),
        ("a.cpp", a.as_str()),
        ("b.cpp", HDR_B),
    ];
    let (patch, report, summary) = wp343_run_edited("hdr-all", &files, &["a.cpp", "b.cpp"], false);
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
        "struct Big { int v; operator Delta() const; };",
        "struct Other { int v; }; struct Big { int v; operator Delta() const; operator Other() const; };",
    );
    let b = "#include \"uses.h\"\ndetail::Big::operator Other() const { return Other{v}; }\n\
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

/// The former negative control of WP-351 (main's fixture): a class member's
/// operator `Big detail::Big::operator+` defined through the pair. WP-5160
/// now lets the split keep the pair and certify a retained spelling, so this
/// shape must still converge in the first round with Clang and Verify both
/// accepting every image (`static_assert` makes a wrong binding a Clang error).
#[test]
fn wp448_member_operator_through_a_pair_keeps_its_binding() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; Big operator+(long b) const; };\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace detail { int moving_detail(); }\n}\n";
    let (patch, report, summary) = wp343_run_summary(
        "wp448-member-operator",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 namespace detail { int moving_detail() { return 2; } } }\n\
                 Big detail::Big::operator+(long b) const { return Big{v + int(b)}; }\n\
                 static_assert(sizeof(legacy::detail::Big) == sizeof(int));\n\
                 int user() { return owned_fn() + dep_anchor() + moving_detail() + (Big{1} + 2).v; }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(patch.contains("+using namespace legacy; using namespace ::acme;"), "{patch}");
    assert!(
        patch.contains("+using namespace ::legacy::detail; using namespace ::acme::detail;"),
        "{patch}"
    );
    assert!(patch.contains("+Big legacy::detail::Big::operator+(long b) const"), "{patch}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}\n{patch}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    wp343_verified("wp448-member-operator", &report, &patch);
}

/// The header shape on main (`HDR_DEP`'s member operator): both directives in
/// `uses.h`, `a.cpp` defines the member operator through the pair, `b.cpp`
/// only uses the movers. Every edited image must pass Clang and Verify.
#[test]
fn wp448_header_member_operator_through_a_pair_keeps_its_binding() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; Big operator+(long b) const; };\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace detail { int moving_detail(); }\n}\n";
    let uses =
        "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n";
    let a = "#include \"uses.h\"\nnamespace legacy { int owned_fn() { return 1; } \
        namespace detail { int moving_detail() { return 2; } } }\n\
        Big detail::Big::operator+(long b) const { return Big{v + int(b)}; }\n\
        int user() { return owned_fn() + dep_anchor() + moving_detail() + (Big{1} + 2).v; }\n";
    let b = "#include \"uses.h\"\nint user2() { return owned_fn() + moving_detail() + dep_anchor(); }\n";
    let (patch, report, summary) = wp343_run_summary(
        "wp448-header-member-operator",
        &[("dep/keep.h", dep), ("own.h", own), ("uses.h", uses), ("a.cpp", a), ("b.cpp", b)],
        &["a.cpp", "b.cpp"],
    );
    assert!(patch.contains("+using namespace legacy; using namespace ::acme;"), "{patch}");
    assert!(
        patch.contains("+using namespace ::legacy::detail; using namespace ::acme::detail;"),
        "{patch}"
    );
    assert!(patch.contains("+Big legacy::detail::Big::operator+(long b) const"), "{patch}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}\n{patch}");
    wp343_verified("wp448-header-member-operator", &report, &patch);
}

/// WP-448: the shared follower is read at file scope and in a function,
/// so U1 keeps it as a single nomination.
fn wp448_follower_fixture(tag: &str, moved_contents: &str) -> (String, Value, Value) {
    wp343_run_summary(
        tag,
        &[
            (
                "dep/keep.h",
                "namespace legacy { int anchor(); namespace detail { struct Big {
int v; Big operator+(long) const;
}; } }\n",
            ),
            ("follower.inc", "using namespace detail;\n"),
            (
                "a.cpp",
                &format!(
                    "#include \"dep/keep.h\"\n\
             namespace legacy {{ int mover() {{ return 1; }} namespace detail {{ {moved_contents} }} }}\n\
             using namespace legacy;\n\
             #include \"follower.inc\"\n\
             Big detail::Big::operator+(long b) const {{ return Big{{v + int(b)}}; }}\n\
             int affect() {{ return anchor() + mover() + (Big{{1}} + 2).v; }}\n"
                ),
            ),
            (
                "b.cpp",
                "#include \"dep/keep.h\"\n\
             using namespace legacy;\n\
             void second() {\n#include \"follower.inc\"\n(void)Big{};\n}\n",
            ),
        ],
        &["a.cpp", "b.cpp"],
    )
}

#[test]
fn wp448_rooted_follower_needs_no_pair_of_its_own() {
    let (patch, report, summary) = wp448_follower_fixture("wp448-rooted-follower", "");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    assert!(patch.contains("+using namespace legacy; using namespace ::acme;"), "{patch}");
    // The retained declarator assumes a plain directive nomination. The exact
    // same unqualified token must get a rooted replacement in the final image.
    assert!(
        patch.contains("\n-using namespace detail;\n+using namespace ::legacy::detail;\n"),
        "{patch}"
    );
    assert!(patch.contains("+Big legacy::detail::Big::operator+(long b) const"), "{patch}");
    assert!(!patch.contains("using namespace ::acme::detail;"), "{patch}");
    wp343_verified("wp448-rooted-follower", &report, &patch);
}

#[test]
fn wp448_follower_cannot_drop_the_moved_nominee() {
    let tag = "wp448-divided-follower";
    let (patch, report, _) = wp448_follower_fixture(tag, "int nested_mover() { return 2; }");
    assert!(!patch.contains("+Big legacy::detail::Big::operator+(long b) const"), "{patch}");
    assert!(!patch.contains("+using namespace ::legacy::detail;"), "{patch}");
    // The block reader prevents a second leg, so Verify still reports the
    // two imports whose moved parts are absent from the fallback image.
    assert_eq!(get_str(&report, "verdict"), Some("not_verified"), "{report:?}\n{patch}");
    assert_eq!(get_u64(get_field(&report, "observers").unwrap(), "mismatch"), Some(1));
}
