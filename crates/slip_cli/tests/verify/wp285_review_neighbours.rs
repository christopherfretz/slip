//! WP-285 review neighbours from `review-probes/285` at 7987bc208.
//! The rejected cases require the exact Kiln compatibility-22 diagnostic.
//! WP-4468 and WP-4467 still need Kiln support for these GNU spellings.

use super::super::{wp261_run, wp268_not_parsed};
use super::wp291_expect_unaccounted_attr;

const UNAV: &str = "__attribute__((availability(android, unavailable)))";

// (owner, name, image template, attribute, expected diagnostic)
const PROBES: &[(&str, &str, &str, &str, &str)] = &[
    // Kiln main accepts: WP-4468 (out-of-line member of a member class template).
    (
        "WP-4468",
        "v1-nested-ct-member-ool",
        "namespace NS { template<class T> struct O { template<class U> struct I { int a(); }; }; template<class T> template<class U> @ int O<T>::I<U>::a() { return 1; } }\nint u() { return NS::O<int>::I<int>().a(); }\n",
        UNAV,
        "'a' is unavailable: not available on Android",
    ),
    // Kiln main correct: WP-4306 (variable template).
    (
        "WP-4306",
        "v2-var-template",
        "namespace NS { template<class T> @ int v = 1; }\nint u() { return NS::v<int>; }\n",
        UNAV,
        "'v<int>' is unavailable: not available on Android",
    ),
    // Kiln main correct: WP-4306 (attribute macro expanded inside `_Pragma`).
    (
        "WP-4306",
        "v3-macro-in-pragma",
        "#define AV availability(android, unavailable)\n@namespace NS { int a() { return 1; } }\n%int u() { return NS::a(); }\n",
        "_Pragma(\"clang attribute push(__attribute__((AV)), apply_to = function)\")\n",
        "'a' is unavailable: not available on Android",
    ),
    // Kiln main correct: WP-4306 (out-of-line member of a non-template class).
    (
        "WP-4306",
        "v4-plain-member-ool",
        "namespace NS { struct X { int a(); }; @ int X::a() { return 1; } }\nint u() { return NS::X().a(); }\n",
        UNAV,
        "'a' is unavailable: not available on Android",
    ),
    // Kiln main correct: WP-4306 (member function template).
    (
        "WP-4306",
        "v6-member-fn-template",
        "namespace NS { struct X { template<class T> @ int a() { return 1; } }; }\nint u() { return NS::X().a<int>(); }\n",
        UNAV,
        "'a' is unavailable: not available on Android",
    ),
    // Kiln main correct: WP-4306 (member of a member class template, in class).
    (
        "WP-4306",
        "v7-nested-ct-member-inclass",
        "namespace NS { template<class T> struct O { template<class U> struct I { @ int a() { return 1; } }; }; }\nint u() { return NS::O<int>::I<int>().a(); }\n",
        UNAV,
        "'a' is unavailable: not available on Android",
    ),
    // Kiln main accepts: WP-4467 (implicit `this` on an out-of-line definition).
    (
        "WP-4467",
        "v8-ctmem-ool-ptt-this",
        "namespace NS { template<class T> struct X { int a(void*, int); }; template<class T> @ int X<T>::a(void*, int) { return 1; } }\nint u() { return NS::X<int>().a(nullptr, 0); }\n",
        "__attribute__((pointer_with_type_tag(mpi,1,2)))",
        "'pointer_with_type_tag' attribute is invalid for the implicit this argument",
    ),
    // Kiln main correct: WP-4308 (`error` on an out-of-line member definition).
    (
        "WP-4308",
        "v9-plain-member-ool-error",
        "namespace NS { struct X { int a(); }; @ int X::a() { return 1; } }\nint u() { return NS::X().a(); }\n",
        "__attribute__((error(\"boom\")))",
        "'error' attribute does not appear on the first declaration",
    ),
];

fn image(text: &str, ns: &str, attr: &str) -> String {
    let pop = if attr.starts_with("_Pragma") { "_Pragma(\"clang attribute pop\")\n" } else { "" };
    text.replace("NS", ns).replace('@', attr).replace('%', pop)
}

fn run(name: &str, text: &str, attr: &str) -> (super::super::Out, slip_model::json::Value) {
    let pre = image(text, "legacy", "");
    let post = image(text, "acme", attr);
    wp261_run(
        &format!("wp285-review-{name}"),
        &[("m.cpp", &pre, &post)],
        &[("m.cpp", "--target=aarch64-linux-android30")],
        "relocate legacy => :: acme",
        None,
    )
}

fn run_pins(owner: &str) {
    let mut seen = 0;
    let mut failures = Vec::new();
    for &(_, name, text, attr, diagnostic) in PROBES.iter().filter(|probe| probe.0 == owner) {
        seen += 1;
        let (out, report) = run(name, text, attr);
        if let Err(err) = wp268_not_parsed(&out, &report, diagnostic) {
            failures.push(format!("{name}: {err}"));
        }
    }
    assert!(seen > 0, "{owner}");
    assert!(failures.is_empty(), "{owner}: {} of {seen}:\n{}", failures.len(), failures.join("\n"));
}

#[test]
#[ignore = "Kiln WP-4468"]
fn wp285_review_nested_member_template_availability() {
    run_pins("WP-4468");
}

#[test]
#[ignore = "Kiln WP-4306"]
fn wp285_review_availability_variants() {
    run_pins("WP-4306");
}

#[test]
#[ignore = "Kiln WP-4467"]
fn wp285_review_out_of_line_type_tag_index() {
    run_pins("WP-4467");
}

#[test]
#[ignore = "Kiln WP-4308"]
fn wp285_review_out_of_line_error() {
    run_pins("WP-4308");
}

/// `v5`: Clang 19 and both Kiln levels accept Android `unavailable` on the
/// out-of-line definition of a class template's static data member, with the
/// same symbols. The retained attribute needs Slip's AVAILABILITY classification.
#[test]
fn wp285_review_static_data_member_control_refuses_unaccounted_availability() {
    let text = "namespace NS { template<class T> struct X { static int v; }; template<class T> @ int X<T>::v = 1; }\nint u() { return NS::X<int>::v; }\n";
    let (out, report) = run("v5-ct-static-data-ool", text, UNAV);
    wp291_expect_unaccounted_attr(
        &out,
        &report,
        &[("indeterminate", "legacy::X::v"), ("derived_indeterminate", "legacy::X::v::<operands>")],
    )
    .unwrap();
}
