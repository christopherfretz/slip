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
fn wp218_refolds_stringized_pins_before_rejudging_ordinary_sites() {
    let stringized = format!(
        "{MOVE}#define EXPECT(expr) ((expr) + int(sizeof(#expr)))\n\
         int main() {{ return EXPECT(detail::f(S{{}})) - 16 + marker_8; }}\n\
         namespace legacy {{ int unrelated() {{ return 0; }} }}\n",
    );
    let ordinary = "namespace legacy {\n\
         template<class T> int pick(T t) { return int(t); }\n\
         int pick(int t) { return t; }\n\
         }\n\
         template<class T> int call(T t) { return legacy::pick(t); }\n\
         int instantiate() { return call(42); }\n";
    let (patch, report, summary) = wp343_run_summary(
        "wp218-str-refold",
        &[("m.cpp", &stringized), ("ordinary.cpp", ordinary), ("dep/lookup.h", LOOKUP)],
        &["m.cpp", "ordinary.cpp"],
    );
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    let guard = rounds
        .iter()
        .find(|round| get_u64(round, "m4.rq.judge.stringized_deferred") == Some(1))
        .unwrap_or_else(|| panic!("no deferral: {summary:?}"));
    assert_eq!(get_str(guard, "stop_reason"), Some("continue"));
    assert!(get_u64(guard, "pins_added").is_some_and(|n| n > 0));
    let guard_pass = &get_field(guard, "judge_passes").unwrap().as_array().unwrap()[0];
    let final_round = rounds.last().unwrap();
    assert_ne!(get_u64(guard, "round"), get_u64(final_round, "round"));
    assert_eq!(get_str(final_round, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(final_round, "m4.rq.cert.post"), Some(1));
    let final_pass = &get_field(final_round, "judge_passes").unwrap().as_array().unwrap()[0];
    assert_ne!(get_str(guard_pass, "overlay"), get_str(final_pass, "overlay"));
    assert_eq!(get_str(final_pass, "overlay"), get_str(&summary, "overlay"));
    assert!(patch.contains("return acme::pick(t);"), "{patch}");
    assert!(
        !patch.lines().any(|line| line.starts_with('+') && line.contains("EXPECT(")),
        "{patch}"
    );
    wp343_verified("wp218-str-refold", &report, &patch);

    let root = test_root("wp218-str-refold-limit");
    let limited = run_with_options(
        &root,
        "1",
        &stringized,
        "",
        &[("dep/lookup.h", LOOKUP), ("ordinary.cpp", ordinary)],
        &[],
    );
    let rounds = get_field(&limited, "rounds").unwrap().as_array().unwrap();
    assert!(
        rounds.iter().all(|round| get_u64(round, "m4.rq.judge.stringized_deferred") == Some(0))
    );
    assert_eq!(get_u64(&limited, "m4.rq.judge.passes"), Some(1), "{limited:?}");
    assert_eq!(get_str(&limited, "stop_reason"), Some("refusal_free"), "{limited:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("acme::pick") && !patch.contains("EXPECT(::acme"), "{patch}");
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
fn wp218_repeated_opening_refusal_pins_lookup_after_one_retry() {
    let root = test_root("wp218-opening-retry-once");
    // Keep a mover in the refused opening after the first pin. The following
    // fold still cannot construct the split: namespace had a macro definition.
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
    assert!(get_u64(&rounds[1], "pins_added").is_some_and(|n| n >= 3), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("+namespace acme::detail"), "{patch}");
}
