//! Review probes for concrete split lookup, stringized arguments and the
//! opening retry (`spec/landed/migrate/WP-450.md`). Each probe states the
//! wrong answer it hunts: an image whose program behaves differently from
//! the original while the run (or Verify) accepts it.
use super::wp438_judge::run_with_options;
use super::*;

const LOOKUP: &str = "namespace legacy::detail { inline int fixed() { return 0; } }
using namespace legacy;
using namespace detail;
";

// The same opening and line-number paste as `wp218_split_lookup.rs`.
const MOVE: &str = "#include \"dep/lookup.h\"
#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy::detail {
struct S {};
int f(S) { return 1; }
}
int CAT(marker_,__LINE__);
";

/// A second TU in which `detail` names a different moving namespace.
const OTHER_HEAD: &str = "namespace legacy::detail { struct S {}; inline int f(S) { return 1; } }
namespace legacy::inner::detail { struct S {}; inline int f(S) { return 3; } }
using namespace legacy::inner;
using namespace legacy::inner::detail;
";

fn exit_of(root: &Path, tu: &str, vfs: bool) -> i32 {
    let vfs_path = root.join("vfs.json");
    let program = root.join(format!("{tu}.{}.out", if vfs { "image" } else { "pre" }));
    clang_runs_fixture(&root.join("src").join(tu), &program, vfs.then_some(vfs_path.as_path()))
}

/// Runs the migration and checks that every TU's program exits as before.
fn same_behaviour(tag: &str, body: &str, policy: &str, files: &[(&str, &str)], tus: &[&str]) {
    let root = test_root(tag);
    let files: Vec<_> =
        std::iter::once(("dep/lookup.h", LOOKUP)).chain(files.iter().copied()).collect();
    let summary = run_with_options(&root, "0", &format!("{MOVE}{body}"), policy, &files, &[]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    eprintln!(
        "{tag}: stop={:?} rounds={:?} pins={:?}\n{patch}",
        get_str(&summary, "stop_reason"),
        get_u64(&summary, "rounds_run"),
        get_u64(&summary, "pins_added")
    );
    if !root.join("vfs.json").exists() {
        return;
    }
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), tus, &patch);
    for tu in tus {
        assert_eq!(exit_of(&root, tu, true), exit_of(&root, tu, false), "{tag}: {tu}\n{patch}");
    }
}

/// (1) Both readers of the shared reference move, but to different
/// namespaces: no single rooted spelling serves both.
#[test]
fn zz_wp450_split_lookup_readers_with_different_moving_targets() {
    same_behaviour(
        "zz450-two-targets",
        "#include \"shared.h\"\nint main() { return call() - 1 + marker_8; }\n",
        "",
        &[
            ("shared.h", "static inline int call() { return detail::f(S{}); }\n"),
            (
                "other.cpp",
                &format!(
                    "{OTHER_HEAD}#include \"shared.h\"\nint main() {{ return call() - 3; }}\n"
                ),
            ),
        ],
        &["m.cpp", "other.cpp"],
    );
}

/// (1) The reference is written in a macro body that two TUs expand with
/// different meanings.
#[test]
fn zz_wp450_split_lookup_macro_body_read_differently() {
    same_behaviour(
        "zz450-macro-reader",
        "#include \"shared.h\"\nint main() { return CALL - 1 + marker_8; }\n",
        "",
        &[
            ("shared.h", "#define CALL detail::f(S{})\n"),
            (
                "other.cpp",
                &format!("{OTHER_HEAD}#include \"shared.h\"\nint main() {{ return CALL - 3; }}\n"),
            ),
        ],
        &["m.cpp", "other.cpp"],
    );
}

/// (1) A using-declaration names the function through the nominated
/// namespace, and another TU reads it as a different function.
#[test]
fn zz_wp450_split_lookup_using_declaration_reader() {
    same_behaviour(
        "zz450-using-decl",
        "#include \"shared.h\"\nint main() { return call() - 1 + marker_8; }\n",
        "",
        &[
            ("shared.h", "using detail::f;\nstatic inline int call() { return f(S{}); }\n"),
            (
                "other.cpp",
                &format!(
                    "{OTHER_HEAD}#include \"shared.h\"\nint main() {{ return call() - 3; }}\n"
                ),
            ),
        ],
        &["m.cpp", "other.cpp"],
    );
}

/// (1) An ADL-only call of the moving function while its argument's class
/// is kept by policy.
#[test]
fn zz_wp450_split_lookup_adl_only_reader_of_a_split_namespace() {
    same_behaviour(
        "zz450-adl-only",
        "int g() { return f(S{}); }\nint main() { return detail::f(S{}) - 1 + marker_8 + g() - 1; }\n",
        "stay legacy::detail::S\n",
        &[],
        &["m.cpp"],
    );
}

/// The Verify verdict of a stringized-argument run, and whether its patch
/// changed the macro invocation.
fn stringized(tag: &str, prelude: &str, main: &str) -> (bool, Option<String>, String) {
    let source = format!("{MOVE}{prelude}{main}");
    let (patch, report, summary) =
        wp343_run_edited(tag, &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)], &["m.cpp"], false);
    let changed =
        patch.lines().any(|l| l.starts_with('+') && l.contains("EXPECT(") && l.contains("acme"));
    let verdict = get_str(&report, "verdict").map(str::to_owned);
    eprintln!(
        "{tag}: stop={:?} changed={changed} verdict={verdict:?}\n{patch}",
        get_str(&summary, "stop_reason")
    );
    (changed, verdict, patch)
}

/// (2) A literal-length change that alters a non-derived selection: any
/// edit of the argument changes the program's value, so Verify must not
/// accept a changed invocation.
fn assert_selection_kept(tag: &str, prelude: &str) {
    let main = "int main() { return EXPECT(detail::f(S{})) - 16 + marker_8; }\n";
    let (changed, verdict, patch) = stringized(tag, prelude, main);
    assert!(!(changed && verdict.as_deref() == Some("verified")), "{tag}: WA\n{patch}");
}

#[test]
fn zz_wp450_stringized_length_deduces_a_template_argument() {
    assert_selection_kept(
        "zz450-str-deduce",
        "template <unsigned long N> int size_of(const char (&)[N]) { return int(N); }\n\
         #define EXPECT(expr) ((expr) + size_of(#expr))\n",
    );
}

#[test]
fn zz_wp450_stringized_length_under_sizeof() {
    assert_selection_kept(
        "zz450-str-sizeof",
        "#define EXPECT(expr) ((expr) + int(sizeof(#expr)))\n",
    );
}

#[test]
fn zz_wp450_stringized_length_selects_an_overload() {
    assert_selection_kept(
        "zz450-str-overload",
        "int sel(const char (&)[15]) { return 15; }\n\
         template <unsigned long N> int sel(const char (&)[N]) { return 99; }\n\
         #define EXPECT(expr) ((expr) + sel(#expr))\n",
    );
}

#[test]
fn zz_wp450_nested_stringization_length_under_sizeof() {
    assert_selection_kept(
        "zz450-str-nested-sizeof",
        "#define STR(x) #x\n#define XSTR(x) STR(x)\n\
         #define EXPECT(expr) ((expr) + int(sizeof(XSTR(expr))))\n",
    );
}

/// (2) Nested `#x` used only as a diagnostic: the literal may follow the
/// edit; whatever the run does, a changed image must verify and behave.
#[test]
fn zz_wp450_nested_stringization_diagnostic() {
    let prelude = "int check(int value, const char *) { return value; }\n\
                   #define STR(x) #x\n#define XSTR(x) STR(x)\n\
                   #define EXPECT(expr) check((expr), XSTR(expr))\n";
    let main = "int main() { return EXPECT(detail::f(S{})) - 1 + marker_8; }\n";
    let (changed, verdict, patch) = stringized("zz450-str-nested", prelude, main);
    assert!(!changed || verdict.as_deref() == Some("verified"), "{patch}");
}

/// (2) The stringized argument is stringized again (a literal of a literal).
#[test]
fn zz_wp450_stringization_of_a_stringized_argument() {
    let prelude = "int check(int value, const char *) { return value; }\n\
                   #define EXPECT_IMPL(x, s) check((x), #s)\n\
                   #define EXPECT(e) EXPECT_IMPL(e, #e)\n";
    let main = "int main() { return EXPECT(detail::f(S{})) - 1 + marker_8; }\n";
    let (changed, verdict, patch) = stringized("zz450-str-twice", prelude, main);
    assert!(!changed || verdict.as_deref() == Some("verified"), "{patch}");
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

const MIXED2: &str = "struct Opaque2;
#define CONVERSIONS2(T) \\
  inline T *unwrap2(Opaque2 *p) { return reinterpret_cast<T *>(p); } \\
  inline Opaque2 *wrap2(const T *p) { return reinterpret_cast<Opaque2 *>(const_cast<T *>(p)); }
namespace legacy {
struct Buffer2 {};
CONVERSIONS2(Buffer2)
}
";

/// (3) Two refused openings in the lookup's TU: neither may be taken as the
/// lookup's single blocker. The run must still end with a behaving image.
#[test]
fn zz_wp450_two_refused_openings_are_not_one_blocker() {
    same_behaviour(
        "zz450-two-openings",
        "#include \"memory.h\"\n#include \"memory2.h\"\n\
         int main() { return detail::f(S{}) - 1 + marker_8; }\n",
        "stay legacy::Buffer\nstay legacy::Buffer2\n",
        &[("memory.h", MIXED), ("memory2.h", MIXED2)],
        &["m.cpp"],
    );
}

/// (3) The opening is refused in one TU only; the lookup sits in a header
/// that a second TU without the opening also reads.
#[test]
fn zz_wp450_retry_with_a_reader_outside_the_openings_tu() {
    same_behaviour(
        "zz450-retry-two-tus",
        "#include \"memory.h\"\n#include \"shared.h\"\nint main() { return call() - 1 + marker_8; }\n",
        "stay legacy::Buffer\n",
        &[
            ("memory.h", MIXED),
            ("shared.h", "static inline int call() { return detail::f(S{}); }\n"),
            (
                "other.cpp",
                "#include \"dep/lookup.h\"\nnamespace legacy::detail { struct S {}; inline int f(S) { return 1; } }\n\
                 #include \"shared.h\"\nint main() { return call() - 1; }\n",
            ),
        ],
        &["m.cpp", "other.cpp"],
    );
}

/// The judge-disabled half of `wp438_judges_a_dependent_call_after_static_conditional_lookup`
/// lost its plan-state assertion (main: `refused`). At this head the run
/// completes by pinning the dependent call; assert that, so a static
/// certificate of the dependent overload set would be caught.
#[test]
fn zz_wp450_wp438_disabled_judge_pins_the_dependent_call() {
    let root = test_root("zz450-wp438-disabled");
    let source = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/migrate_run/wp438_judge.rs"),
    )
    .unwrap();
    let start =
        source.find("const SOURCE: &str = r#\"").unwrap() + "const SOURCE: &str = r#\"".len();
    let end = start + source[start..].find("\"#;").unwrap();
    let summary = run_with_options(&root, "0", &source[start..end], "", &[], &[]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    eprintln!(
        "plan_state={:?} stop={:?} pins={:?}\n{patch}",
        get_str(&summary, "plan_state"),
        get_str(&summary, "stop_reason"),
        get_u64(&summary, "pins_added")
    );
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert!(get_u64(&summary, "pins_added").is_some_and(|n| n > 0), "{summary:?}");
    assert!(!patch.contains("acme::pick") && !patch.contains("namespace acme {"), "{patch}");
}

/// (2) Main refuses (and pins) a stringized argument whose literal length
/// selects a template argument; this head plans the edit, and only Verify
/// rejects the image (`not_verified`). Fails at this head.
#[test]
fn zz_wp450_length_selected_stringized_literal_is_not_planned() {
    let (changed, verdict, patch) = stringized(
        "zz450-str-not-planned",
        "#define EXPECT(expr) ((expr) + int(sizeof(#expr)))\n",
        "int main() { return EXPECT(detail::f(S{})) - 16 + marker_8; }\n",
    );
    assert!(!changed, "verdict={verdict:?}\n{patch}");
}
