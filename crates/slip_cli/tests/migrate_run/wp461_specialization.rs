//! WP-461. Specialization members in a split namespace (spec/landed/migrate/WP-461.md).
use super::*;

const HELD: &str = "stay legacy::yaml::held\n";
const EXPLICIT: &str = "template<> struct ScalarTraits<int> { static int f(); };";
const DEFINITION: &str = "int yaml::ScalarTraits<int>::f() { return 0; }";

fn source(class: &str, definition: &str, call: &str) -> String {
    format!(
        "namespace legacy {{ namespace yaml {{
int held() {{ return 1; }}
template<class T> struct ScalarTraits;
{class}
int extra() {{ return 2; }}
}} }}
using namespace legacy;
{definition}
int main() {{ return {call}; }}
"
    )
}

/// Compile and execute both images. Strict Verify also checks the caller and
/// the independently spelled arguments, in addition to the declarator.
fn check(tag: &str, text: &str, policy: &str) -> (Value, String) {
    let (summary, posts, _, report) =
        wp387_head_sites::run_and_verify(tag, &[("main.cpp", text)], policy);
    let post = posts.into_iter().next().unwrap();
    let root = test_root(&format!("{tag}-call"));
    let main = root.join("main.cpp");
    for (label, contents) in [("before", text), ("after", post.as_str())] {
        fs::write(&main, contents).unwrap();
        assert_eq!(clang_runs_fixture(&main, &root.join(label), None), 0, "{tag}: {contents}");
    }
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{tag}: {report:?}\n{post}");
    (summary, post)
}

fn moves(tag: &str, class: &str, definition: &str, call: &str) {
    let (summary, post) = check(tag, &source(class, definition, call), HELD);
    let expected = definition.replacen("yaml::", "acme::yaml::", 1);
    assert!(post.contains(&expected), "{tag}: {post}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{tag}: {post}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{tag}: {post}");
}

#[test]
fn wp461_scalar_traits_keeps_the_template_id() {
    moves("wp461-int", EXPLICIT, DEFINITION, "yaml::ScalarTraits<int>::f()");
}

#[test]
fn wp461_float_data_preserves_the_static_data_declarator() {
    let text = source(
        "template<> struct ScalarTraits<long double> { static constexpr const char *spec = \"%La\"; };",
        "constexpr const char *yaml::ScalarTraits<long double>::spec;",
        "yaml::ScalarTraits<long double>::spec[0] != '%'",
    ).replace("ScalarTraits", "FloatData").replace("yaml", "itanium_demangle");
    let (summary, post) = check("wp461-data", &text, "stay legacy::itanium_demangle::held\n");
    assert!(
        post.contains(
            "constexpr const char *acme::itanium_demangle::FloatData<long double>::spec;"
        ),
        "{post}"
    );
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{post}");
}

#[test]
fn wp461_partial_preserves_the_renamed_parameter() {
    moves(
        "wp461-partial",
        "template<class T> struct ScalarTraits<T*> { static constexpr int k = 7; static int f(); };",
        "template<class U> int yaml::ScalarTraits<U*>::f() { return k; }",
        "yaml::ScalarTraits<int*>::f() - 7",
    );
}

#[test]
fn wp461_nested_class_keeps_the_enclosing_specialization() {
    moves(
        "wp461-nested",
        "template<> struct ScalarTraits<int> { static constexpr int k = 5; struct Nested; };",
        "struct yaml::ScalarTraits<int>::Nested { static int f() { return k; } };",
        "yaml::ScalarTraits<int>::Nested::f() - 5",
    );
}

#[test]
fn wp461_staying_primary_cannot_leave_a_specialization_behind() {
    let (_, post) = check(
        "wp461-primary",
        &source(EXPLICIT, DEFINITION, "yaml::ScalarTraits<int>::f()"),
        "stay legacy::yaml::ScalarTraits\n",
    );
    assert!(post.contains("legacy::yaml::ScalarTraits<int>::f()"), "{post}");
    assert!(!post.contains("acme::yaml::ScalarTraits<int>"), "{post}");
}

#[test]
fn wp461_lost_body_binding_blocks_the_move() {
    let (summary, post) = check(
        "wp461-body",
        &source(
            EXPLICIT,
            "int yaml::ScalarTraits<int>::f() { return held(); }",
            "yaml::ScalarTraits<int>::f() - 1",
        ),
        HELD,
    );
    assert!(post.contains("legacy::yaml::ScalarTraits<int>::f()"), "{post}");
    assert!(get_u64(&summary, "pins_added").unwrap() >= 1, "{post}");
}
