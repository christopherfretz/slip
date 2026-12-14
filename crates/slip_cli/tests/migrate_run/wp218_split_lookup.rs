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
