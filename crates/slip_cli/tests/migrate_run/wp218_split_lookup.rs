//! Concrete split lookup and retry (`spec/landed/migrate/WP-450.md`).
use super::wp438_judge::run_with_options;
use super::*;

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
    assert!(get_u64(classes, "stringized_argument_mismatch").is_some_and(|n| n > 0), "{summary:?}");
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

#[test]
fn wp218_former_macro_definition_clears_after_the_opening_pin() {
    let root = test_root("wp218-opening-retry-once");
    // On the placement integration pin both conversion and unrelated are
    // pinned by the opening. Round two can certify the two file lookups.
    let header = format!(
        "#define namespace namespace\n#undef namespace\n{}",
        MIXED.replace("CONVERSIONS(Buffer)\n}", "CONVERSIONS(Buffer)\nint unrelated();\n}")
    );
    let summary = migrate(
        &root,
        "#include \"memory.h\"\nint main() { return detail::f(S{}) - 1 + marker_8; }\n",
        "stay legacy::Buffer\n",
        &[("memory.h", &header)],
        &[],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert_eq!(get_u64(&rounds[0], "lookup_retries"), Some(2), "{summary:?}");
    assert_eq!(get_u64(&rounds[1], "lookup_retries"), Some(0), "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "pins_added"), Some(2));
    assert_eq!(get_u64(&rounds[1], "pins_added"), Some(0));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("::acme::detail::f(::acme::detail::S{})"), "{patch}");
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

/// The first reader fails its guard. The next fold still has an independent
/// stringized edit, but has spent its single run-wide Verify pass.
#[test]
fn wp218_spent_budget_pins_the_remaining_argument_on_the_next_fold() {
    let root = test_root("wp218-stringized-spent");
    let first = format!(
        "{MOVE}#define EXPECT(expr) ((expr) + int(sizeof(#expr)))\n\
         int main() {{ return EXPECT(detail::f(S{{}})) - 16 + marker_8; }}\n"
    );
    let other = format!("{MOVE}{DIAGNOSTIC}")
        .replace("detail", "second")
        .replace("lookup.h", "other.h")
        .replace("marker_", "other_")
        .replace("main()", "helper()");
    let header = LOOKUP.replace("detail", "second");
    let summary = run_with_options(
        &root,
        "1",
        &first,
        "",
        &[("dep/lookup.h", LOOKUP), ("dep/other.h", &header), ("other.cpp", &other)],
        &[],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    let pins: Vec<_> = rounds.iter().map(|r| get_u64(r, "pins_added").unwrap()).collect();
    assert_eq!(pins, [2, 2, 0], "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int unrelated()"), "{patch}");
    assert!(!patch.lines().any(|l| l.starts_with('+') && l.contains("EXPECT(")), "{patch}");
}

const ARG_CALL: &str = "#include \"memory.h\"\n#define IDENT(x) x\n\
    int main() { return IDENT(detail::f(S{})) - 1 + marker_8; }\n";

#[test]
fn wp457_reasks_both_argument_names_then_verifies_the_overlay() {
    let root = test_root("wp457-arg");
    let declared = root.join("declared.decl");
    let summary = migrate(
        &root,
        ARG_CALL,
        "stay legacy::Buffer\n",
        &[("memory.h", MIXED)],
        &["--declared", declared.to_str().unwrap()],
    );
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert_eq!(rounds.len(), 2, "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "lookup_retries"), Some(2));
    assert_eq!(get_u64(&rounds[0], "pins_added"), Some(1));
    assert_eq!(get_u64(&rounds[1], "movers"), Some(2));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("IDENT(::acme::detail::f(::acme::detail::S{}))"), "{patch}");
    let src = root.join("src");
    let main = src.join("m.cpp");
    assert_eq!(clang_runs_fixture(&main, &root.join("pre"), None), 0);
    assert_eq!(clang_runs_fixture(&main, &root.join("post"), Some(&root.join("vfs.json"))), 0);
    let store = root.join("store");
    let plan = get_str(&summary, "plan").unwrap();
    let mut args = os(&["parse", "--plan", plan, "-j", "1"]);
    for (flag, path) in [("--store", &store), ("--owned", &src), ("--readonly", &src.join("dep"))] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, _, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{err}");
    let report = root.join("verify.json");
    let mut args = os(&[
        "verify",
        "--plan",
        plan,
        "--overlay",
        get_str(&summary, "overlay").unwrap(),
        "--round",
        "1",
        "-j",
        "1",
    ]);
    for (flag, path) in [("--store", &store), ("--declared", &declared), ("--report", &report)] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, _, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{err}");
    let verified = json::parse(&fs::read(report).unwrap()).unwrap();
    assert_eq!(get_str(&verified, "verdict"), Some("verified"));
}

#[test]
fn wp457_an_argument_that_still_cannot_bind_takes_the_pin() {
    let root = test_root("wp457-still-blocked");
    // The first opening decision is repaired. The second lookup still has
    // no concrete split session. D-1 can repair the separate file use of S.
    let source = r#"namespace legacy { namespace detail { int held() {return 1;} } }
using namespace legacy;
using namespace detail;
#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy { namespace detail {
struct S {};
int f(S) { return 1; }
} }
int CAT(marker_,__LINE__);
#include "mixed.h"
#define IDENT(x) x
int main() { return IDENT(detail::f(S{})) - 1 + marker_10; }
"#;
    let summary = run_with_options(
        &root,
        "4",
        source,
        "stay legacy::Buffer\nstay legacy::detail::held\n",
        &[("mixed.h", MIXED)],
        &["--closed-world"],
    );
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert_eq!(rounds.len(), 3, "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "lookup_retries"), Some(1));
    assert!(rounds[1..].iter().all(|r| get_u64(r, "lookup_retries") == Some(0)));
    assert_eq!(get_u64(&rounds[1], "pins_added"), Some(1));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("IDENT(::legacy::detail::f("), "{patch}");
    let main = root.join("src/m.cpp");
    assert_eq!(clang_runs_fixture(&main, &root.join("post"), Some(&root.join("vfs.json"))), 0);
}
