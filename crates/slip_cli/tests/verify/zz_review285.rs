//! zz WP-285 review probes (not for merge): variants the WP-285 generator does
//! not cross. Clang 19.1.7 rejects every post-image but `v5`; Slip at the pin
//! verifies all of them. Each must-not-verify probe names the Kiln owner; the
//! texts are Kiln main `fdbce93ed` at `-fclang-compat=22` (Clang's where Kiln
//! main still accepts).

use super::{wp261_run, wp268_not_parsed};

const UNAV: &str = "__attribute__((availability(android, unavailable)))";

/// `(name, image with `NS` and `@` for the attribute, attribute, expected text)`.
const PROBES: &[(&str, &str, &str, &str)] = &[
    // Kiln main accepts: WP-4468 (out-of-line member of a member class template).
    (
        "v1-nested-ct-member-ool",
        "namespace NS { template<class T> struct O { template<class U> struct I { int a(); }; }; template<class T> template<class U> @ int O<T>::I<U>::a() { return 1; } }\nint u() { return NS::O<int>::I<int>().a(); }\n",
        UNAV,
        "'a' is unavailable: not available on Android",
    ),
    // Kiln main correct: WP-4306 (variable template).
    (
        "v2-var-template",
        "namespace NS { template<class T> @ int v = 1; }\nint u() { return NS::v<int>; }\n",
        UNAV,
        "'v<int>' is unavailable: not available on Android",
    ),
    // Kiln main correct: WP-4306 (attribute macro expanded inside `_Pragma`).
    (
        "v3-macro-in-pragma",
        "#define AV availability(android, unavailable)\n@namespace NS { int a() { return 1; } }\n%int u() { return NS::a(); }\n",
        "_Pragma(\"clang attribute push(__attribute__((AV)), apply_to = function)\")\n",
        "'a' is unavailable: not available on Android",
    ),
    // Kiln main correct: WP-4306 (out-of-line member of a non-template class).
    (
        "v4-plain-member-ool",
        "namespace NS { struct X { int a(); }; @ int X::a() { return 1; } }\nint u() { return NS::X().a(); }\n",
        UNAV,
        "'a' is unavailable: not available on Android",
    ),
    // Kiln main correct: WP-4306 (member function template).
    (
        "v6-member-fn-template",
        "namespace NS { struct X { template<class T> @ int a() { return 1; } }; }\nint u() { return NS::X().a<int>(); }\n",
        UNAV,
        "'a' is unavailable: not available on Android",
    ),
    // Kiln main correct: WP-4306 (member of a member class template, in class).
    (
        "v7-nested-ct-member-inclass",
        "namespace NS { template<class T> struct O { template<class U> struct I { @ int a() { return 1; } }; }; }\nint u() { return NS::O<int>::I<int>().a(); }\n",
        UNAV,
        "'a' is unavailable: not available on Android",
    ),
    // Kiln main accepts: WP-4467 (implicit `this` on an out-of-line definition).
    (
        "v8-ctmem-ool-ptt-this",
        "namespace NS { template<class T> struct X { int a(void*, int); }; template<class T> @ int X<T>::a(void*, int) { return 1; } }\nint u() { return NS::X<int>().a(nullptr, 0); }\n",
        "__attribute__((pointer_with_type_tag(mpi,1,2)))",
        "'pointer_with_type_tag' attribute is invalid for the implicit this argument",
    ),
    // Kiln main correct: WP-4308 (`error` on an out-of-line member definition).
    (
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

fn run(name: &str, text: &str, attr: &str) -> (super::Out, slip_model::json::Value) {
    let pre = image(text, "legacy", "");
    let post = image(text, "acme", attr);
    wp261_run(
        &format!("zz-review285-{name}"),
        &[("m.cpp", &pre, &post)],
        &[("m.cpp", "--target=aarch64-linux-android30")],
        "relocate legacy => :: acme",
        None,
    )
}

#[test]
#[ignore = "zz review-285: Kiln WP-4306/4308/4467/4468 variants"]
fn zz_review285_variants_must_not_verify() {
    let mut failures = Vec::new();
    for (name, text, attr, diagnostic) in PROBES {
        let (out, report) = run(name, text, attr);
        if let Err(e) = wp268_not_parsed(&out, &report, diagnostic) {
            failures.push(format!("{name}: {}", e.chars().take(160).collect::<String>()));
        }
    }
    assert!(failures.is_empty(), "{} of {}:\n{}", failures.len(), PROBES.len(), failures.join("\n"));
}

/// `v5`: Clang 19 and both Kiln levels accept Android `unavailable` on the
/// out-of-line definition of a class template's static data member, with the
/// same symbols. Slip verifies, which is correct.
#[test]
fn zz_review285_static_data_member_control_verifies() {
    let text = "namespace NS { template<class T> struct X { static int v; }; template<class T> @ int X<T>::v = 1; }\nint u() { return NS::X<int>::v; }\n";
    let (out, report) = run("v5-ct-static-data-ool", text, UNAV);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_eq!(super::str_at(&report, "verdict"), "verified");
}
