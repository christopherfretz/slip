//! Concrete split lookup and retry (`spec/landed/migrate/WP-450.md`).
use super::wp438_judge::run_with_options;
use super::*;
use std::collections::BTreeSet;

const LOOKUP: &str = "namespace legacy::detail { inline int fixed() { return 0; } }
using namespace legacy;
using namespace detail;
";

// A hypothetical inserted opening can shift the line-number paste. The
// actual block plan renames the entered opening at its written token.
const MOVE: &str = "#include \"dep/lookup.h\"
#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy::detail {
struct S {};
int f(S) { return 1; }
}
int CAT(marker_,__LINE__);
";

fn migrate(
    root: &Path,
    body: &str,
    policy: &str,
    files: &[(&str, &str)],
    options: &[&str],
) -> Value {
    let files: Vec<_> =
        std::iter::once(("dep/lookup.h", LOOKUP)).chain(files.iter().copied()).collect();
    run_with_options(root, "0", &format!("{MOVE}{body}"), policy, &files, options)
}

#[test]
fn wp218_uses_the_exact_opening_for_nominal_lookup_refusals() {
    let root = test_root("wp218-exact-opening");
    let summary =
        migrate(&root, "int main() { return detail::f(S{}) - 1 + marker_8; }\n", "", &[], &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme::detail"), "{patch}");
    assert!(patch.contains("::acme::detail::f(::acme::detail::S{})"), "{patch}");
    wp343_compile_image(
        "wp218-exact",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

#[test]
fn wp218_reader_disagreement_keeps_the_shared_reference_pinned() {
    let root = test_root("wp218-disagree");
    let summary = migrate(
        &root,
        "#include \"shared.h\"\nint main() { return call() - 1 + marker_8; }\n",
        "",
        &[
            ("shared.h", "inline int call() { return detail::f(S{}); }\n"),
            (
                "other.cpp",
                "namespace other {\nnamespace detail {\nstruct S {};\nint f(S) { return 2; }\n}\nusing namespace detail;\n#include \"shared.h\"\n}\n",
            ),
        ],
        &[],
    );
    assert!(get_u64(&summary, "pins_added").is_some_and(|n| n > 0), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        !patch.contains("+namespace acme::detail") && !patch.contains("+++ b/shared.h"),
        "{patch}"
    );
}

#[test]
fn wp218_certifies_a_stringized_argument_in_the_exact_split() {
    let source = format!(
        "{MOVE}int check(int value, const char *) {{ return value; }}\n\
         #define EXPECT_IMPL(expr, diagnostic) check((expr), diagnostic)\n\
         #define EXPECT(expr) EXPECT_IMPL(expr, #expr)\n\
         int main() {{ return EXPECT(detail::f(S{{}})) - 1 + marker_8; }}\n",
    );
    let (patch, report, summary) = wp343_run_summary(
        "wp218-stringized",
        &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)],
        &["m.cpp"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(patch.contains("EXPECT(::acme::detail::f(::acme::detail::S{}))"), "{patch}");
    wp343_verified("wp218-stringized", &report, &patch);
    assert!(
        get_field(&report, "strings").and_then(|v| get_u64(v, "changed")).is_some_and(|n| n > 0)
    );
}

#[test]
fn wp218_sizeof_stringized_argument_keeps_its_original_length() {
    assert_length_sensitive_argument(
        "wp218-str-sizeof",
        "#define EXPECT(expr) ((expr) + int(sizeof(#expr)))\n",
    );
}

#[test]
fn wp218_stringized_argument_keeps_deduced_array_bound() {
    assert_length_sensitive_argument(
        "wp218-str-deduction",
        "template <unsigned long N> int size_of(const char (&)[N]) { return int(N); }\n\
         #define EXPECT(expr) ((expr) + size_of(#expr))\n",
    );
}

#[test]
fn wp218_stringized_argument_keeps_selected_overload() {
    assert_length_sensitive_argument(
        "wp218-str-overload",
        "int sel(const char (&)[15]) { return 15; }\n\
         template <unsigned long N> int sel(const char (&)[N]) { return 99; }\n\
         #define EXPECT(expr) ((expr) + sel(#expr))\n",
    );
}

#[test]
fn wp218_nested_stringization_keeps_its_original_length() {
    assert_length_sensitive_argument(
        "wp218-str-nested-sizeof",
        "#define STR(x) #x\n#define XSTR(x) STR(x)\n\
         #define EXPECT(expr) ((expr) + int(sizeof(XSTR(expr))))\n",
    );
}

fn assert_length_sensitive_argument(tag: &str, prelude: &str) {
    let unrelated = "namespace legacy { int unrelated() { return 0; } }\n";
    let source = format!(
        "{MOVE}{prelude}int main() {{ return EXPECT(detail::f(S{{}})) - 16 + marker_8; }}\n\
         {unrelated}",
    );
    let (patch, report, summary) =
        wp343_run_edited(tag, &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)], &["m.cpp"], false);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let classes =
        get_field(get_field(&summary, "stayer_census").unwrap(), "pinned_by_class").unwrap();
    // Kiln WP-5379 proves runtime pointer decay at plan time and rejects
    // length-observed / non-decaying stringized copies before the judge runs.
    assert_eq!(
        get_u64(classes, "spell_rejected:admit_image_lookup_failed"),
        Some(2),
        "{summary:?}"
    );
    assert!(
        !patch.lines().any(|line| line.starts_with('+') && line.contains("EXPECT(")),
        "{patch}"
    );
    assert!(patch.contains("+namespace acme { int unrelated()"), "{patch}");
    wp343_verified(tag, &report, &patch);
}

const MIXED: &str = "struct Opaque;
#define CONVERSIONS(T) \\
  inline T *unwrap(Opaque *p) { return reinterpret_cast<T *>(p); } \\
  inline Opaque *wrap(const T *p) { return reinterpret_cast<Opaque *>(const_cast<T *>(p)); }
namespace legacy {
struct Buffer {};
CONVERSIONS(Buffer)
}
";

#[test]
fn wp218_reasks_the_lookup_after_the_openings_pin() {
    let root = test_root("wp218-opening-retry");
    let summary = migrate(
        &root,
        "#include \"memory.h\"\nint main() { return detail::f(S{}) - 1 + marker_8; }\n",
        "stay legacy::Buffer\n",
        &[("memory.h", MIXED)],
        &[],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(get_u64(&summary, "rounds_run").is_some_and(|n| n > 1), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("::acme::detail::f(::acme::detail::S{})"), "{patch}");
    assert!(!patch.contains("+++ b/memory.h"), "{patch}");
}

/// Round 1 refuses `memory.h`'s opening on the first `#if 1` conditional
/// envelope (`hold()` stays, pinning only `Tag`), which makes
/// `adl_on_tag(Tag)` stay by ADL in round 2 and turns the second `#if 1`
/// envelope mixed in the SAME opening, exercising the per-opening one-retry
/// cap. `#include "memory.h"` comes before `MOVE`'s `CAT(marker_, __LINE__)`
/// paste so Kiln's A7 paste check does not refuse the opening on round 1.
const RETRY_HEADER: &str = "#pragma once\n\
namespace legacy {\n\
#if 1\n\
struct Tag {};\n\
int hold() { return 7; }\n\
#endif\n\
int later_hold() { return 1; }\n\
#if 1\n\
int adl_on_tag(Tag) { return 2; }\n\
int move_me() { return 3; }\n\
#endif\n\
}\n";

#[test]
fn wp218_repeated_opening_refusal_pins_lookup_after_one_retry() {
    // The lookups need Kiln's in-place session, which answers in a round with
    // a refused opening (`spec/migrate.md` §11.13). `legacy::sys` splits
    // (`keep()` stays) and `use()` nominates `sys::fs` by a relative
    // directive, so Kiln refuses that session (`DirectiveNomination`): the
    // three split lookups (`detail::f`, `S` and `sys::g`) fail in round 1 and
    // retry once. `legacy::other` moves on its own and publishes.
    let root = test_root("wp218-opening-retry-once");
    let main_src = format!(
        "#include \"memory.h\"\n{MOVE}\
namespace legacy {{ namespace sys {{ namespace fs {{ int h() {{ return 0; }} }} int g() {{ return 0; }} }} }}\n\
namespace legacy {{ namespace sys {{ int keep() {{ return 0; }} }} }}\n\
namespace legacy {{ namespace other {{ int z() {{ return 0; }} }} }}\n\
int use() {{ using namespace sys::fs; return h(); }}\n\
int main() {{ return detail::f(S{{}}) - 1 + marker_9 + sys::g() + sys::keep() + use() + legacy::other::z(); }}\n"
    );
    let summary = run_with_options(
        &root,
        "0",
        &main_src,
        "stay legacy::hold()\nstay legacy::later_hold()\nstay legacy::sys::keep()\n",
        &[("dep/lookup.h", LOOKUP), ("memory.h", RETRY_HEADER)],
        &[],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert_eq!(get_u64(&rounds[0], "lookup_retries"), Some(3), "{summary:?}");
    assert_eq!(get_u64(&rounds[1], "lookup_retries"), Some(0), "{summary:?}");
    assert_eq!(get_u64(&rounds[1], "pins_added"), Some(4), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("+namespace acme::detail"), "{patch}");
    assert!(patch.contains("+namespace acme { namespace other {"), "{patch}");
    assert!(patch.contains("+ acme::other::z(); }"), "{patch}");
    wp343_compile_image(
        "wp218-opening-retry-once",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// The same repeated opening refusal without the session refusal: Kiln's
/// in-place session certifies the lookups in round 1, against round 1's own
/// partition, so nothing retries and `detail` moves once the opening is cured
/// (`spec/migrate.md` §11.13).
#[test]
fn wp218_repeated_opening_refusal_session_certifies_the_lookups() {
    let root = test_root("wp218-opening-session");
    let main_src = format!(
        "#include \"memory.h\"\n{MOVE}int main() {{ return detail::f(S{{}}) - 1 + marker_9; }}\n"
    );
    let summary = run_with_options(
        &root,
        "0",
        &main_src,
        "stay legacy::hold()\nstay legacy::later_hold()\n",
        &[("dep/lookup.h", LOOKUP), ("memory.h", RETRY_HEADER)],
        &[],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert!(rounds.len() > 1, "{summary:?}");
    assert!(rounds.iter().all(|r| get_u64(r, "lookup_retries") == Some(0)), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme::detail {"), "{patch}");
    assert!(patch.contains("::acme::detail::f(::acme::detail::S{})"), "{patch}");
    assert!(!patch.contains("+++ b/memory.h"), "{patch}");
    wp343_compile_image(
        "wp218-opening-session",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// WP-450: a failed post-image parse has no digest mismatch to attribute.
#[test]
fn wp218_stringized_static_assert_pins_the_argument_and_keeps_the_other_move() {
    let source = format!(
        "{MOVE}template <unsigned long N> constexpr int len_is_15() {{ static_assert(N == 15); return 0; }}\n\
         #define EXPECT(expr) ((expr) + len_is_15<sizeof(#expr)>())\n\
         int main() {{ return EXPECT(detail::f(S{{}})) - 1 + marker_8; }}\n\
         namespace legacy {{ int unrelated() {{ return 0; }} }}\n"
    );
    let tag = "wp218-stringized-static-assert";
    let (patch, report, summary) =
        wp343_run_edited(tag, &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)], &["m.cpp"], false);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(2), "{summary:?}");
    assert!(patch.contains("+namespace acme { int unrelated()"), "{patch}");
    assert!(!patch.lines().any(|l| l.starts_with('+') && l.contains("EXPECT(")), "{patch}");
    wp343_verified(tag, &report, &patch);
}

const DIAGNOSTIC: &str = "int check(int value, const char *) { return value; }\n\
    #define EXPECT_IMPL(expr, diagnostic) check((expr), diagnostic)\n\
    #define EXPECT(expr) EXPECT_IMPL(expr, #expr)\n\
    int main() { return EXPECT(detail::f(S{})) - 1 + marker_8; }\n\
    namespace legacy { int unrelated() { return 0; } }\n";

/// WP-450: no judge means no certificate, even for a harmless literal.
#[test]
fn wp218_judge_disabled_stringized_takes_the_ordinary_refusal() {
    let root = test_root("wp218-stringized-disabled");
    let summary = migrate(&root, DIAGNOSTIC, "", &[], &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let classes =
        get_field(get_field(&summary, "stayer_census").unwrap(), "pinned_by_class").unwrap();
    assert_eq!(
        get_u64(classes, "spell_rejected:admit_image_lookup_failed"),
        Some(2),
        "{classes:?}"
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int unrelated()"), "{patch}");
    assert!(!patch.lines().any(|l| l.starts_with('+') && l.contains("EXPECT(")), "{patch}");
}

/// WP-450: at the round cap neither the failed edit nor the rest of the image is published.
#[test]
fn wp218_stringized_last_round_withholds_the_whole_image() {
    let root = test_root("wp218-stringized-last");
    let source = format!(
        "{MOVE}#define EXPECT(expr) ((expr) + int(sizeof(#expr)))\n\
         int main() {{ return EXPECT(detail::f(S{{}})) - 16 + marker_8; }}\n\
         namespace legacy {{ int unrelated() {{ return 0; }} }}\n"
    );
    let summary = run_with_options(
        &root,
        "1",
        &source,
        "",
        &[("dep/lookup.h", LOOKUP)],
        &["--max-rounds", "1"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("max_rounds"), "{summary:?}");
    assert_eq!(get_field(&summary, "overlay"), Some(&Value::Null));
    assert!(fs::read_to_string(root.join("final.patch")).unwrap_or_default().is_empty());
}

/// The first reader fails its guard in the judge, spending the single run-wide
/// Verify pass. The next fold still has an independent stringized edit in
/// `other.cpp`, which must pin because the judge budget is spent.
#[test]
fn wp218_spent_budget_pins_the_remaining_argument_on_the_next_fold() {
    let root = test_root("wp218-stringized-spent");
    // Dependent overload set whose move collides with an existing `acme::pick(long)`:
    // round 1 reaches the judge and is refuted there, spending the 1-pass budget.
    let first = "namespace acme { int pick(long) { return 99; } }\n\
                 namespace legacy {\n\
                 template <class T> int pick(T t) { return int(t); }\n\
                 int pick(int t) { return t; }\n\
                 }\n\
                 template <class T> int call(T t) { return legacy::pick(t); }\n\
                 int main() { return call(42L) - 42; }\n";
    let other = format!("{MOVE}{DIAGNOSTIC}")
        .replace("detail", "second")
        .replace("lookup.h", "other.h")
        .replace("marker_", "other_")
        .replace("main()", "helper()");
    let header = LOOKUP.replace("detail", "second");
    let summary = run_with_options(
        &root,
        "1",
        first,
        "",
        &[("dep/lookup.h", LOOKUP), ("dep/other.h", &header), ("other.cpp", &other)],
        &[],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    let pins: Vec<_> = rounds.iter().map(|r| get_u64(r, "pins_added").unwrap()).collect();
    assert_eq!(pins, [2, 2, 0], "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "m4.rq.judge.passes"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&rounds[1], "m4.rq.judge.passes"), Some(0), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int unrelated()"), "{patch}");
    assert!(!patch.contains("acme::pick(t)"), "{patch}");
    assert!(!patch.contains("EXPECT(::acme::second::f"), "{patch}");
    // WP-266 review (F3): the second round's pins are the stringized argument's
    // subjects, each with an `adopted` line of that source (`spec/harness.md` §6.6).
    let explain = fs::read_to_string(root.join("store/pins-explain.2")).unwrap();
    let rows = pin_adoption::adopted(&[explain]);
    let keys: BTreeSet<&str> = rows.iter().map(|r| r[1].as_str()).collect();
    assert_eq!(keys.len(), 2, "{rows:?}");
    for key in keys {
        let mine: Vec<_> = rows.iter().filter(|r| r[1] == key).collect();
        assert!(
            mine.iter().any(|r| r[2] == "stringized_argument_mismatch"
                && r[3] == "source=stringized"
                && r[4] == format!("subject={key}")),
            "{rows:?}"
        );
        assert!(!mine.iter().any(|r| r[3] == "source=none"), "{rows:?}");
    }
}
