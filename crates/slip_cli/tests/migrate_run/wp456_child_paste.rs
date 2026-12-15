//! WP-456, migrate §11. D-1 certifies a replacement in the rendered image.
use super::*;

const POLICY: &str = "stay legacy::detail::held\n";

const POSITION: &str = r"namespace legacy { namespace detail { int held() {return 1;} } }
using namespace legacy;
using namespace detail;
#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy { namespace detail {
struct S {};
int f(S) { return 1; }
} }
int CAT(marker_,__LINE__);
int main() { return detail::f(S{}) - 1 + marker_10; }
";

const STATE: &str = r"namespace legacy { namespace detail { int held() {return 1;} } }
using namespace legacy;
using namespace detail;
#define VALUE 1
namespace legacy { namespace detail {
struct S {};
int f(S) { return VALUE; }
} }
#undef VALUE
#define VALUE 2
int after = VALUE;
int main() { return detail::f(S{}) - 1; }
";

const REDIRECT: &str = r"#define VALUE 1
namespace legacy { namespace detail { namespace nested {
int f(int) { return VALUE; }
} } }
#undef VALUE
#define VALUE 2
int after = VALUE;
namespace acme { namespace alt { namespace nested { int f(int) { return 2; } } } }
namespace legacy { namespace detail {
#define detail alt
int held() { return nested::f(1) - 1; }
#undef detail
} }
int main() { return legacy::detail::held(); }
";

fn accepted(tag: &str, source: &str, count: u64, call: &str) -> String {
    let (summary, posts, _, report) =
        wp387_head_sites::run_and_verify(tag, &[("main.cpp", source)], POLICY);
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{report:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0));
    assert_eq!(get_u64(&summary, "m4.rq.cert.post"), Some(1));
    let census = get_field(&summary, "stayer_census").unwrap();
    assert_eq!(get_u64(census, "movers"), Some(count));
    assert_eq!(get_u64(census, "stayers"), Some(1));
    let post = posts.into_iter().next().unwrap();
    assert!(post.contains(call), "{post}");
    let root = test_root(tag);
    for (image, text) in [("before", source), ("after", post.as_str())] {
        let file = root.join(format!("{image}.cpp"));
        fs::write(&file, text).unwrap();
        assert_eq!(clang_runs_fixture(&file, &root.join(image), None), 0, "{text}");
    }
    post
}

#[test]
fn wp456_position_builtin_and_macro_state_need_the_post_image() {
    for (tag, source) in [("wp456-line", POSITION), ("wp456-state", STATE)] {
        let disabled = test_root(&format!("{tag}-disabled"));
        let summary = wp438_judge::run_with_options(&disabled, "0", source, POLICY, &[], &[]);
        assert_eq!(get_u64(&summary, "m4.rq.cert.post").unwrap_or(0), 0);
        assert_eq!(get_str(&summary, "plan_state"), Some("refused"));
        assert!(fs::read(disabled.join("final.patch")).unwrap().is_empty());
        let post = accepted(tag, source, 2, "return ::acme::detail::f(S{})");
        assert!(post.contains("namespace legacy { namespace detail { int held()"));
    }
}

#[test]
fn wp456_a_well_formed_redirected_call_is_refuted() {
    let plain = REDIRECT.replace("#define detail alt\n", "");
    let post = accepted("wp456-match", &plain, 1, "return ::acme::detail::nested::f(1)");
    // The macro only affects the inserted component. The bad image still
    // compiles and dispatches to the other overload.
    let root = test_root("wp456-wrong");
    let bad = root.join("bad.cpp");
    fs::write(&bad, post.replace("int held()", "#define detail alt\nint held()")).unwrap();
    assert_eq!(clang_runs_fixture(&bad, &root.join("bad"), None), 1);
    let summary = wp438_judge::run_with_options(&root, "4", REDIRECT, POLICY, &[], &[]);
    assert_eq!(get_u64(&summary, "m4.rq.judge.refuted"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&summary, "m4.rq.cert.post").unwrap_or(0), 0);
    assert_eq!(get_u64(&summary, "pins_added"), Some(1));
    assert_eq!(get_str(&summary, "plan_state"), Some("refused"));
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
}
