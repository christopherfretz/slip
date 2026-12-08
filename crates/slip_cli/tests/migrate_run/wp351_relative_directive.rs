//! WP-351 (`spec/landed/migrate/WP-351.md`): a paired directive whose target is
//! written relative to another directive (`using namespace legacy;` then `using
//! namespace sys;`, `sys` found through the first) is written from the global
//! namespace and paired, so every nomination is kept. Each fixture runs end to end
//! with real `clang++` on every post-image and `slip verify` on every edited
//! observer ([`wp343_run`]); `static_assert`s on return types make a lookup that
//! resolves differently in the image a Clang rejection.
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
        patch.contains("\n using namespace legacy;\n-using namespace sys;\n")
            && added(
                &patch,
                &[
                    "using namespace ::acme;",
                    "using namespace ::legacy::sys;",
                    "using namespace ::acme::sys;",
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
                "using namespace ::acme;",
                "using namespace ::legacy::sys::fs;",
                "using namespace ::acme::sys::fs;",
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
            "--- uses.h\n+++ uses.h\n@@ -1,4 +1,6 @@\n #pragma once\n #include \"own.h\"\n \
             using namespace legacy;\n-using namespace sys;\n+using namespace ::acme;\n\
             +using namespace ::legacy::sys;\n+using namespace ::acme::sys;\n"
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
                "using namespace ::acme;",
                "using namespace ::legacy::sys;",
                "using namespace ::acme::sys;",
                "using namespace ::legacy::sys::fs;",
                "using namespace ::acme::sys::fs;",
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
                "using namespace ::legacy::sys;",
                "namespace acme { namespace sys { } } using namespace ::acme::sys;",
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
                "using namespace ::acme;",
                "using namespace ::legacy::sys;",
                "using namespace ::acme::sys;",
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
        added(&patch, &["using namespace ::legacy::sys;", "using namespace ::acme::sys;"]),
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
/// is ambiguous in `a.cpp`'s). In the next round `legacy::sys` keeps no movers'
/// part, so U1 keeps the follower; WP-361 writes it from the global namespace
/// (its walk through the pair would find the empty opening of `acme::sys`), so
/// the first directive keeps its pair and verify accepts. Before WP-361 the pair
/// was dropped and verify reported the first directive's nomination.
#[test]
fn wp351_contested_header_target_pins_the_pair_subjects() {
    let own = "#pragma once\nnamespace legacy {\nint owned_fn();\n\
        namespace sys { int moving_sys(); }\n}\n";
    let (patch, report) = wp343_run(
        "header-contested",
        &[
            ("dep/keep.h", DEP),
            ("own.h", own),
            ("uses.h", "#pragma once\nusing namespace legacy;\nusing namespace sys;\n"),
            (
                "a.cpp",
                &format!(
                    "#include \"dep/keep.h\"\n#include \"own.h\"\n#include \"uses.h\"\n{DEFS}\
                     int user() {{ return owned_fn() + stays_sys() + moving_sys(); }}\n"
                ),
            ),
            (
                "b.cpp",
                "#include \"own.h\"\n#include \"uses.h\"\nint user2() { return moving_sys(); }\n",
            ),
        ],
        &["a.cpp", "b.cpp"],
    );
    assert!(patch.contains("\n+ int moving_sys() { return 2; }\n"), "{patch}");
    assert!(
        patch.contains(
            "\n using namespace legacy;\n-using namespace sys;\n+using namespace ::acme;\n\
             +using namespace ::legacy::sys;\n"
        ),
        "{patch}"
    );
    wp343_verified("header-contested", &report, &patch);
}

/// The convergence review's repro (`SlowDynamicAPInt.cpp`'s `SlowDynamicAPInt
/// detail::operator+(...)`): once the first directive is paired, `detail` would
/// find both `legacy::detail` and `acme::detail`, so a stayer's declarator
/// written through it would be respelled from the root, which Kiln does not
/// certify for an operator (`declarator_placement_unknown`). Pinning the pair's
/// subjects cannot cure it (a pair stands while its nominee keeps a movers'
/// part), so every round pinned more movers and the run never converged. The
/// pair is not written instead: the declarator is kept, the rooted follower is
/// still paired, and the first round's plan is accepted.
#[test]
fn wp351_uncertified_declarator_through_a_pair_unpairs_it() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; };\nBig operator+(const Big &a, long b);\n}\n}\n";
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
                 Big detail::operator+(const Big &a, long b) { return Big{a.v + int(b)}; }\n\
                 int user() { return owned_fn() + dep_anchor() + moving_detail() + (Big{1} + 2).v; }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(
        patch.contains("\n using namespace legacy;\n-using namespace detail;\n")
            && added(
                &patch,
                &["using namespace ::legacy::detail;", "using namespace ::acme::detail;"]
            )
            && !patch.contains("using namespace ::acme;\n"),
        "{patch}"
    );
    assert!(
        !patch.contains("-Big detail::operator+")
            || patch.contains("\n+Big detail::operator+(const Big &a, long b)"),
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

/// The header shape of the convergence rule: both directives in `uses.h`, the
/// stayer's operator declarator `Big detail::operator+` that Kiln does not certify
/// through `legacy`'s pair in `a.cpp` only.
const HDR_DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
    struct Big { int v; };\nBig operator+(const Big &a, long b);\n}\n}\n";
const HDR_OWN: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
    namespace detail { int moving_detail(); }\n}\n";
const HDR_USES: &str =
    "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n";
const HDR_DEFS: &str = "namespace legacy { int owned_fn() { return 1; } \
    namespace detail { int moving_detail() { return 2; } } }\n";
const HDR_OPERATOR: &str =
    "Big detail::operator+(const Big &a, long b) { return Big{a.v + int(b)}; }\n";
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
/// which Clang accepts (`wp343_run_edited`).
fn assert_header_pair_contested(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> String {
    let (patch, _, summary) = wp343_run_edited(tag, files, tus, false);
    assert_eq!(round_sites(&summary, 1, "contested"), 1, "{tag}: {summary:?}\n{patch}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(2), "{tag}: {summary:?}");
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
    assert_header_pair_contested("hdr-two", &files, &["a.cpp", "b.cpp"]);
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
    assert_header_pair_contested("hdr-three", &files, &["b.cpp", "a.cpp", "c.cpp"]);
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
    assert_header_pair_contested("hdr-order", &files, &["b.cpp", "a.cpp"]);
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
    assert_header_pair_contested("hdr-nested", &files, &["a.cpp", "b.cpp"]);
}

/// Each round pins only the pair's subjects (the movers the directive reaches in
/// that round). Once the first round's are kept in place, `legacy::detail` keeps
/// no movers' part and U1 keeps the follower, which `b.cpp` writes from the global
/// namespace (WP-361) while `a.cpp` still withholds the pair for its operator's
/// declarator: the pair is contested again and the next movers it reaches are
/// pinned, until the pin budget refuses the plan and no image is written. Before
/// WP-361 `b.cpp` dropped the pair in the second round (the follower was ambiguous
/// through it), and the rest of `legacy` moved with the first directive's
/// nomination dropped, which verify reported.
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
    let (patch, _, summary) =
        wp343_run_edited("hdr-many", &files, &["a.cpp", "b.cpp", "c.cpp"], false);
    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else { panic!("{summary:?}") };
    let pins: Vec<_> = rounds.iter().map(|r| get_u64(r, "pins_added").unwrap_or(0)).collect();
    // owned_fn and moving_detail; then m0..m5, the movers declared before the
    // directive; then the rest.
    assert_eq!(pins, [2, 6, 6, 0], "{summary:?}");
    for round in 1..=3 {
        assert!(round_sites(&summary, round, "contested") >= 1, "{round}: {summary:?}");
    }
    // The refusal is the contest's: the rounds end refusal-free, and the
    // plan is refused because the pins the contests added exceed the budget.
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(round_sites(&summary, 4, "contested"), 0, "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(14), "{summary:?}");
    assert_eq!(get_field(&summary, "pins_over_budget"), Some(&Value::Bool(true)), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("refused"), "{summary:?}");
    assert!(patch.is_empty(), "{patch}");
}

/// Control: no includer has the uncertified declarator, so every includer
/// writes the pair and the rooted follower, and verify accepts.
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
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert!(
        added(
            &patch,
            &[
                "using namespace ::acme;",
                "using namespace ::legacy::detail;",
                "using namespace ::acme::detail;"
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
        "Big operator+(const Big &a, long b);",
        "Big operator+(const Big &a, long b);\nBig operator+(const Big &a, int b);",
    );
    let b = "#include \"uses.h\"\nBig detail::operator+(const Big &a, int b) { return Big{a.v + b}; }\n\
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
