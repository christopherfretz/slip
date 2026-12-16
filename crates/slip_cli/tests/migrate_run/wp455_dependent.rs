//! WP-455. Delaying a pin must never answer the lookup.
use super::*;

const SOURCE: &str = r"#define FIXED namespace legacy { int shared(); }
FIXED
namespace legacy { int shared() { return 1; } }
namespace legacy {
template<class T> int countl_zero(T x) { return x == 0; }
template<class T> int countl_one(T x) { return legacy::countl_zero<T>(~x); }
int extra() { return 2; }
}
int main() { return legacy::countl_one(0); }
";

fn checked(tag: &str, source: &str, policy: &str) -> (String, Value) {
    let (summary, posts, _, report) =
        wp387_head_sites::run_and_verify(tag, &[("main.cpp", source)], policy);
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{tag}: {report:?}");
    let root = test_root(tag);
    for (image, text) in [("pre", source), ("post", posts[0].as_str())] {
        let main = root.join(format!("{image}.cpp"));
        fs::write(&main, text).unwrap();
        assert_eq!(clang_runs_fixture(&main, &root.join(image), None), 0, "{tag}: {text}");
    }
    (posts.into_iter().next().unwrap(), summary)
}

fn recovered(tag: &str, source: &str, call: &str) {
    let (post, summary) = checked(tag, source, "");
    assert!(post.contains("namespace legacy { int shared() { return 1; } }"), "{post}");
    assert!(post.contains("return acme::countl_one(0);"), "{post}");
    assert!(post.contains(call), "{post}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(1), "{post}");
    let census = get_field(&summary, "stayer_census").unwrap();
    assert_eq!(get_u64(census, "stayers"), Some(1), "{post}");
    assert_eq!(get_u64(get_field(census, "pinned_by_class").unwrap(), "macro_body"), Some(1));
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert_eq!(rounds.len(), 2);
    assert_eq!(get_u64(&rounds[0], "pins_added"), Some(1));
    assert_eq!(get_u64(&rounds[0], "dependent_retries"), Some(1));
    assert_eq!(get_u64(&rounds[0], "m4.rq.cert.post"), Some(0));
    assert_eq!(get_u64(&rounds[1], "dependent_retries"), Some(0));
    assert_eq!(get_u64(&rounds[1], "m4.rq.cert.post"), Some(1));
}

#[test]
fn wp455_independent_macro_pin_recovers_definition_candidates() {
    recovered("wp455-plain", SOURCE, "return acme::countl_zero<T>(~x);");
}

fn nested(import: &str) -> String {
    let target = "template<class T> int countl_zero(T x) { return x == 0; }";
    SOURCE.replace(target, &format!("namespace impl {{ {target} }}\n{import}"))
}

#[test]
fn wp455_alias_preserves_the_target() {
    let alias = nested("namespace inner = impl;")
        .replace("legacy::countl_zero", "legacy::inner::countl_zero");
    recovered("wp455-alias", &alias, "return acme::impl::countl_zero<T>(~x);");
}

#[test]
fn wp455_using_preserves_the_shadow_and_its_target() {
    recovered(
        "wp455-using",
        &nested("using impl::countl_zero;"),
        "return acme::countl_zero<T>(~x);",
    );
}

fn stays(tag: &str, source: &str) {
    let (post, summary) = checked(tag, source, "");
    assert!(post.contains("return legacy::countl_one(0)"), "{post}");
    assert!(post.contains("return legacy::countl_zero"), "{post}");
    assert!(post.contains("namespace acme"), "{post}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert_eq!(rounds.len(), 2);
    assert!(rounds.iter().all(|r| get_u64(r, "dependent_retries") == Some(0)));
}

#[test]
fn wp455_staying_overload_still_wins() {
    // The ordinary overload in the fixed opening wins over the template.
    // Silently dropping it changes the executable's exit code.
    let mixed = SOURCE
        .replace("int shared();", "int shared(); int countl_zero(int) { return 7; }")
        .replace("countl_zero<T>", "countl_zero")
        .replace("countl_one(0);", "countl_one(0) - 7;");
    stays("wp455-split", &mixed);
}

#[test]
fn wp455_no_retry_when_the_callee_itself_is_the_conflict() {
    let same = SOURCE
        .replace("int shared();", "template<class T> int countl_zero(T);")
        .replace("namespace legacy { int shared() { return 1; } }\n", "");
    stays("wp455-same", &same);
}

#[test]
fn wp455_split_using_qualifier_needs_the_ordinary_pins_after_one_retry() {
    let source = nested("using impl::countl_zero;")
        .replace("namespace impl {", "namespace impl { int held() { return 99; }");
    let (post, summary) = checked("wp455-using-split", &source, "stay legacy::impl::held\n");
    assert!(post.contains("return legacy::countl_one(0);"), "{post}");
    assert!(post.contains("using ::acme::impl::countl_zero;"), "{post}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert_eq!(rounds.len(), 3);
    assert_eq!(get_u64(&rounds[0], "dependent_retries"), Some(1));
    assert_eq!(get_u64(&rounds[1], "dependent_retries"), Some(0));
    assert_eq!(get_u64(&rounds[1], "pins_added"), Some(2));
    assert_eq!(get_u64(&rounds[1], "m4.rq.cert.post"), Some(0));
}

#[test]
fn wp455_disabled_judge_and_last_round_keep_ordinary_pins() {
    for (tag, limit, options, reason, adopted) in [
        ("wp455-disabled", "0", &[][..], "refusal_free", 3),
        ("wp455-last", "4", &["--max-rounds", "1"][..], "max_rounds", 0),
        ("wp455-cap", "4", &["--max-pins", "0"][..], "max_pins", 0),
    ] {
        let root = test_root(tag);
        let summary = wp438_judge::run_with_options(&root, limit, SOURCE, "", &[], options);
        assert_eq!(get_str(&summary, "stop_reason"), Some(reason), "{tag}");
        assert_eq!(get_u64(&summary, "pins_added"), Some(adopted), "{tag}");
        let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
        assert!(rounds.iter().all(|r| get_u64(r, "dependent_retries") == Some(0)));
        if adopted == 0 {
            assert!(get_str(&summary, "overlay").is_none(), "{tag}");
        }
    }
}

#[test]
fn wp455_multi_observer_header_retries_only_when_all_readers_agree() {
    let header = r"namespace legacy {
template<class T> int countl_zero(T x) { return x == 0; }
template<class T> int countl_one(T x) { return legacy::countl_zero<T>(~x); }
int extra() { return 2; }
}
";
    let agree_a = r#"#define FIXED namespace legacy { int shared(); }
FIXED
namespace legacy { int shared() { return 1; } }
#include "h.h"
int call_a() { return legacy::countl_one(0); }
"#;
    let agree_b = r#"#define FIXED namespace legacy { int shared(); }
FIXED
namespace legacy { int shared(); }
#include "h.h"
int call_b() { return legacy::countl_one(1); }
"#;
    let (patch, report, summary) = wp343_run_summary(
        "wp455-multi-agree",
        &[("h.h", header), ("a.cpp", agree_a), ("b.cpp", agree_b)],
        &["a.cpp", "b.cpp"],
    );
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{report:?}");
    assert!(patch.contains("return acme::countl_zero<T>(~x);"), "{patch}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert_eq!(rounds.len(), 2, "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "dependent_retries"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&rounds[1], "dependent_retries"), Some(0), "{summary:?}");
    assert_eq!(get_u64(&rounds[1], "m4.rq.cert.post"), Some(1), "{summary:?}");

    // When the second observer's conflict is the callee itself, the union of
    // conflicts intersects the call's subjects, so no retry is granted.
    let disagree_b = r#"#define FIXED_C namespace legacy { template<class T> int countl_zero(T); }
FIXED_C
#include "h.h"
int call_b() { return legacy::countl_one(1); }
"#;
    let (patch, report, summary) = wp343_run_summary(
        "wp455-multi-disagree",
        &[("h.h", header), ("a.cpp", agree_a), ("b.cpp", disagree_b)],
        &["a.cpp", "b.cpp"],
    );
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{report:?}");
    assert!(!patch.contains("return acme::countl_zero<T>(~x);"), "{patch}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert!(rounds.iter().all(|r| get_u64(r, "dependent_retries") == Some(0)), "{summary:?}");
}

#[test]
fn wp455_unqualified_adl_dependent_call_is_not_retried() {
    let source = r"#define FIXED namespace legacy { int shared(); }
FIXED
namespace legacy { int shared() { return 1; } }
namespace legacy {
struct Tag {};
template<class T> int pick(T x, Tag) { return x != 0; }
template<class T> int call(T x) { return pick(x, Tag{}); }
}
template<class T> int adl_call(T x) { return pick(x, legacy::Tag{}); }
int main() { return legacy::call(0) + adl_call(0); }
";
    let (post, summary) = checked("wp455-adl", source, "");
    assert!(post.contains("return acme::call(0) + adl_call(0);"), "{post}");
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    assert!(rounds.iter().all(|r| get_u64(r, "dependent_retries") == Some(0)), "{summary:?}");
}
