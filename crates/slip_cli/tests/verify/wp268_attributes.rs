//! Post-image attribute diagnostics and weak-import changes from the WP-268 review.

use super::{
    Out, WP268_AVAILABILITY_PRE, assert_verdict, groups, states, wp261_run, wp268_not_parsed,
};
use slip_model::json::Value;

struct Image {
    name: &'static str,
    args: &'static str,
    pre: &'static str,
    post: &'static str,
}

impl Image {
    fn verify(&self) -> (Out, Value) {
        wp261_run(
            self.name,
            &[("m.cpp", self.pre, self.post)],
            &[("m.cpp", self.args)],
            "relocate legacy => :: acme",
            None,
        )
    }
}

fn assert_diagnosed(images: &[(Image, &str)]) {
    let failures: Vec<_> = images
        .iter()
        .filter_map(|(image, diagnostic)| {
            let (out, report) = image.verify();
            wp268_not_parsed(&out, &report, diagnostic)
                .err()
                .map(|error| format!("{}: {error}", image.name))
        })
        .collect();
    assert!(failures.is_empty(), "{} post-images:\n{}", failures.len(), failures.join("\n"));
}

fn assert_changed(image: &Image, unit: &str) {
    let (out, report) = image.verify();
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(groups(&report), [("changed".to_owned(), unit.to_owned())], "{out:?}");
}

/// [`assert_changed`] for every image, reporting every failure.
fn assert_all_changed(images: &[(Image, &str)]) {
    let failures: Vec<_> = images
        .iter()
        .filter_map(|(image, unit)| {
            let (out, report) = image.verify();
            let got = groups(&report);
            let ok = out.code() == Some(1)
                && super::str_at(&report, "verdict") == "not_verified"
                && got == [("changed".to_owned(), (*unit).to_owned())];
            (!ok).then(|| format!("{}: expected changed {unit}, got {got:?}, {out:?}", image.name))
        })
        .collect();
    assert!(failures.is_empty(), "{} images:\n{}", failures.len(), failures.join("\n"));
}

const ANDROID_AVAILABILITY_SUBJECTS: &[(Image, &str)] = &[
        (
            Image {
                name: "wp268-fr3-x13",
                args: "--target=x86_64-linux-android30",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace acme { int a() __attribute__((availability(android, unavailable))); int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'a' is unavailable: not available on Android",
        ),
        (
            Image {
                name: "wp268-fr3-x16",
                args: "--target=aarch64-linux-android30",
                pre: "namespace legacy { extern int v; int v = 1; }
int u() { return legacy::v; }
",
                post: "namespace acme { extern int v __attribute__((availability(android, unavailable))); int v = 1; }
int u() { return acme::v; }
",
            },
            "'v' is unavailable: not available on Android",
        ),
        (
            Image {
                name: "wp268-fr3-x17",
                args: "--target=aarch64-linux-android30",
                pre: "namespace legacy { enum E { e }; }
int u() { return legacy::e; }
",
                post: "namespace acme { enum E { e __attribute__((availability(android, unavailable))) }; }
int u() { return acme::e; }
",
            },
            "'e' is unavailable: not available on Android",
        ),
        (
            Image {
                name: "wp268-fr3-x18",
                args: "--target=aarch64-linux-android30",
                pre: "namespace legacy { typedef int T; }
int u() { legacy::T t = 1; return t; }
",
                post: "namespace acme { typedef int T __attribute__((availability(android, unavailable))); }
int u() { acme::T t = 1; return t; }
",
            },
            "'T' is unavailable: not available on Android",
        ),
        (
            Image {
                name: "wp268-fr3-x19",
                args: "--target=aarch64-linux-android30",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace acme { [[clang::availability(android, unavailable)]] int a(); int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'a' is unavailable: not available on Android",
        ),
        (
            Image {
                name: "wp268-fr3-x22",
                args: "--target=aarch64-linux-android30",
                pre: "namespace legacy { template <class T> T a(); template <class T> T a() { return 1; } }
int u() { return legacy::a<int>(); }
",
                post: "namespace acme { template <class T> T a() __attribute__((availability(android, unavailable))); template <class T> T a() { return 1; } }
int u() { return acme::a<int>(); }
",
            },
            "'a<int>' is unavailable: not available on Android",
        ),
        (
            Image {
                name: "wp268-fr3-x29",
                args: "--target=aarch64-linux-android30",
                pre: "namespace legacy { struct S { int x; }; }
int u() { legacy::S s; s.x = 1; return 0; }
",
                post: "namespace acme { struct S { int x __attribute__((availability(android, unavailable))); }; }
int u() { acme::S s; s.x = 1; return 0; }
",
            },
            "'x' is unavailable: not available on Android",
        ),
        (
            Image {
                name: "wp268-fr3-x31",
                args: "--target=aarch64-linux-android30",
                pre: WP268_AVAILABILITY_PRE,
                post: "#pragma clang attribute push(__attribute__((availability(android, unavailable))), apply_to = function)
namespace acme { int a(); }
#pragma clang attribute pop
namespace acme { int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'a' is unavailable: not available on Android",
        ),
        (
            Image {
                name: "wp268-fr3-y10",
                args: "--target=aarch64-linux-android30",
                pre: "namespace legacy { struct S { S(); int x = 1; }; inline S::S() {} }
int u() { legacy::S s; return s.x; }
",
                post: "namespace acme { struct S { S() __attribute__((availability(android, unavailable))); int x = 1; }; inline S::S() {} }
int u() { acme::S s; return s.x; }
",
            },
            "'S' is unavailable: not available on Android",
        ),
        (
            Image {
                name: "wp268-fr4-p02",
                args: "--target=aarch64-linux-android30",
                pre: WP268_AVAILABILITY_PRE,
                post: "#pragma clang attribute push(__attribute__((availability(android, unavailable))), apply_to = any(function, variable))
namespace acme { int a(); }
#pragma clang attribute pop
namespace acme { int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'a' is unavailable: not available on Android",
        ),
        (
            Image {
                name: "wp268-fr4-p03",
                args: "--target=aarch64-linux-android30",
                pre: "namespace legacy { extern int v; }
int u() { return legacy::v; }
",
                post: "#pragma clang attribute push(__attribute__((availability(android, unavailable))), apply_to = variable(is_global))
namespace acme { extern int v; }
#pragma clang attribute pop
int u() { return acme::v; }
",
            },
            "'v' is unavailable: not available on Android",
        ),
        (
            Image {
                name: "wp268-fr4-p04",
                args: "--target=aarch64-linux-android30",
                pre: "namespace legacy { struct S { int x; }; }
int u() { legacy::S s{1}; return s.x; }
",
                post: "#pragma clang attribute push(__attribute__((availability(android, unavailable))), apply_to = record)
namespace acme { struct S { int x; }; }
#pragma clang attribute pop
int u() { acme::S s{1}; return s.x; }
",
            },
            "'S' is unavailable: not available on Android",
        ),
        (
            Image {
                name: "wp268-fr3-x14d",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace acme { __attribute__((availability(1))) int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "expected a platform name, e.g., 'macos'",
        ),
];

#[test]
#[ignore = "Kiln WP-4306"]
fn android_availability_subjects() {
    assert_diagnosed(ANDROID_AVAILABILITY_SUBJECTS);
}

#[test]
#[ignore = "Kiln WP-4415"]
fn bare_availability_requires_a_platform() {
    assert_diagnosed(&[
        (
            Image {
                name: "wp268-fr3-x14",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace acme __attribute__((availability)) { int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'availability' attribute takes one argument",
        ),
        (
            Image {
                name: "wp268-fr3-x14b",
                args: "--target=aarch64-linux-android30",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace acme __attribute__((availability)) { int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'availability' attribute takes one argument",
        ),
        (
            Image {
                name: "wp268-fr3-x14c",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace acme { __attribute__((availability)) int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'availability' attribute takes one argument",
        ),
        (
            Image {
                name: "wp268-fr4-sf3-x14c-android31",
                args: "--target=aarch64-linux-android31",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace acme { __attribute__((availability)) int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'availability' attribute takes one argument",
        ),
    ]);
}

const WP4307_SUBJECTS_BY_POSITION: &[(Image, &str)] = &[
        (
            Image {
                name: "wp268-fr3-x01",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace [[clang::objc_root_class]] acme { int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'clang::objc_root_class' attribute only applies to Objective-C interfaces",
        ),
        (
            Image {
                name: "wp268-fr3-x03",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: "namespace legacy { int v = 1; int a() { return v; } }
int u() { return legacy::a(); }
",
                post: "namespace acme { __attribute__((objc_root_class)) int v = 1; int a() { return v; } }
int u() { return acme::a(); }
",
            },
            "'objc_root_class' attribute only applies to Objective-C interfaces",
        ),
        (
            Image {
                name: "wp268-fr3-x04",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: "namespace legacy { enum E { e }; int a() { return e; } }
int u() { return legacy::a(); }
",
                post: "namespace acme { enum E { e __attribute__((vecreturn)) }; int a() { return e; } }
int u() { return acme::a(); }
",
            },
            "'vecreturn' attribute only applies to classes",
        ),
        (
            Image {
                name: "wp268-fr3-x07",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: "namespace legacy { typedef int T; int a() { T t = 1; return t; } }
int u() { return legacy::a(); }
",
                post: "namespace acme { typedef int T __attribute__((carries_dependency)); int a() { T t = 1; return t; } }
int u() { return acme::a(); }
",
            },
            "'carries_dependency' attribute only applies to parameters, Objective-C methods, and functions",
        ),
        (
            Image {
                name: "wp268-fr3-x23",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace acme { int a() { return 1; } }
int u() { [[clang::objc_root_class]] return acme::a(); }
",
            },
            "'clang::objc_root_class' attribute cannot be applied to a statement",
        ),
        (
            Image {
                name: "wp268-fr3-x28",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: "namespace legacy { using T = int; int a() { T t = 1; return t; } }
int u() { return legacy::a(); }
",
                post: "namespace acme { using T __attribute__((objc_root_class)) = int; int a() { T t = 1; return t; } }
int u() { return acme::a(); }
",
            },
            "'objc_root_class' attribute only applies to Objective-C interfaces",
        ),
        (
            Image {
                name: "wp268-fr3-y06",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: "namespace legacy { int a(int x) { return x; } }
int u() { return legacy::a(1); }
",
                post: "namespace acme { int a(int x __attribute__((objc_root_class))) { return x; } }
int u() { return acme::a(1); }
",
            },
            "'objc_root_class' attribute only applies to Objective-C interfaces",
        ),
        (
            Image {
                name: "wp268-fr3-y07",
                args: "--target=aarch64-linux-android30",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace acme __attribute__((objc_root_class)) { int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'objc_root_class' attribute only applies to Objective-C interfaces",
        ),
        (
            Image {
                name: "wp268-fr3-y08",
                args: "",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace acme __attribute__((objc_root_class)) { int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'objc_root_class' attribute only applies to Objective-C interfaces",
        ),
        (
            Image {
                name: "wp268-fr3-y11",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace acme { [[clang::vecreturn]] int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'clang::vecreturn' attribute only applies to classes",
        ),
        (
            Image {
                name: "wp268-fr3-y13",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: "namespace legacy { int v = 1; int a() { return v; } }
int u() { return legacy::a(); }
",
                post: "namespace acme { __attribute__((carries_dependency)) int v = 1; int a() { return v; } }
int u() { return acme::a(); }
",
            },
            "'carries_dependency' attribute only applies to parameters, Objective-C methods, and functions",
        ),
        (
            Image {
                name: "wp268-fr3-x20",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: "namespace legacy { int v = 1; int a() { return v; } }
int u() { return legacy::a(); }
",
                post: r#"namespace acme { __attribute__((error("x"))) int v = 1; int a() { return v; } }
int u() { return acme::a(); }
"#,
            },
            "'error' attribute only applies to functions",
        ),
        (
            Image {
                name: "wp268-fr3-x21",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: "namespace legacy { struct S { int x; }; }
int u() { legacy::S s{1}; return s.x; }
",
                post: r#"namespace acme { struct [[gnu::warning("w")]] S { int x; }; }
int u() { acme::S s{1}; return s.x; }
"#,
            },
            "'gnu::warning' attribute only applies to functions",
        ),
];

#[test]
#[ignore = "Kiln WP-4307"]
fn attribute_subjects_by_position_and_spelling() {
    assert_diagnosed(WP4307_SUBJECTS_BY_POSITION);
}

#[test]
#[ignore = "Kiln WP-4370"]
fn remaining_attribute_subjects_by_position_and_spelling() {
    assert_diagnosed(&[
        (
            Image {
                name: "wp268-fr3-x02",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace acme { [[clang::reinitializes]] int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'clang::reinitializes' attribute only applies to non-static non-const member functions",
        ),
        (
            Image {
                name: "wp268-fr3-x05",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: "namespace legacy { int a(int x) { return x; } }
int u() { return legacy::a(1); }
",
                post: "namespace acme { int a([[clang::reinitializes]] int x) { return x; } }
int u() { return acme::a(1); }
",
            },
            "'clang::reinitializes' attribute only applies to non-static non-const member functions",
        ),
        (
            Image {
                name: "wp268-fr3-x06",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: "namespace legacy { struct S { int x; }; }
int u() { legacy::S s{1}; return s.x; }
",
                post: "namespace acme { struct __attribute__((reinitializes)) S { int x; }; }
int u() { acme::S s{1}; return s.x; }
",
            },
            "'reinitializes' attribute only applies to non-static non-const member functions",
        ),
        (
            Image {
                name: "wp268-fr3-x33",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace acme __attribute__((reinitializes)) { int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'reinitializes' attribute only applies to non-static non-const member functions",
        ),
        (
            Image {
                name: "wp268-fr3-x34",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace [[clang::reinitializes]] acme { int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'clang::reinitializes' attribute only applies to non-static non-const member functions",
        ),
        (
            Image {
                name: "wp268-fr4-sf3-x34-aarch64",
                args: "--target=aarch64-linux-gnu",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace [[clang::reinitializes]] acme { int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'clang::reinitializes' attribute only applies to non-static non-const member functions",
        ),
    ]);
}

// Clang 19 rejects these subjects and clang 22 accepts them with a warning.
// Kiln follows clang 22 at its default `-fclang-compat=22`, which Slip uses,
// so no Kiln WP flips them. Kiln main `889e6a2a0` at `-fclang-compat=19`
// gives exactly these clang 19 diagnostics, which name the attribute
// unscoped in every spelling.
const COMPAT_LEVEL_SUBJECTS: &[(Image, &str)] = &[
        (
            Image {
                name: "wp268-fr3-x35",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace acme __attribute__((try_acquire_capability(true))) { int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'try_acquire_capability' attribute only applies to functions",
        ),
        (
            Image {
                name: "wp268-fr4-ns-try-acquire",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace acme __attribute__((try_acquire_capability)) { int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'try_acquire_capability' attribute only applies to functions",
        ),
        (
            Image {
                name: "wp268-fr4-ns-try-acquire-shared",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace acme __attribute__((try_acquire_shared_capability)) { int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'try_acquire_shared_capability' attribute only applies to functions",
        ),
        (
            Image {
                name: "wp268-fr4-q01",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: "struct S;
namespace legacy { int (S::*p)(void*, int); }
int u() { return legacy::p != nullptr; }
",
                post: "struct S;
namespace acme { int (S::*p)(void*, int) __attribute__((pointer_with_type_tag(mpi,1,2))); }
int u() { return acme::p != nullptr; }
",
            },
            "'pointer_with_type_tag' attribute only applies to non-K&R-style functions",
        ),
        (
            Image {
                name: "wp268-fr4-q02",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: "namespace legacy { int v = 1; int a() { return v; } }
int u() { return legacy::a(); }
",
                post: "namespace acme { __attribute__((try_acquire_capability(true))) int v = 1; int a() { return v; } }
int u() { return acme::a(); }
",
            },
            "'try_acquire_capability' attribute only applies to functions",
        ),
        (
            Image {
                name: "wp268-fr4-q03",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: "namespace legacy { struct S { int x; }; }
int u() { legacy::S s{1}; return s.x; }
",
                post: "namespace acme { struct [[clang::try_acquire_capability(true)]] S { int x; }; }
int u() { acme::S s{1}; return s.x; }
",
            },
            "'try_acquire_capability' attribute only applies to functions",
        ),
        (
            Image {
                name: "wp268-fr4-sf3-x35-android31",
                args: "--target=aarch64-linux-android31",
                pre: WP268_AVAILABILITY_PRE,
                post: "namespace acme __attribute__((try_acquire_capability(true))) { int a() { return 1; } }
int u() { return acme::a(); }
",
            },
            "'try_acquire_capability' attribute only applies to functions",
        ),
];

#[test]
#[ignore = "design 257r limit 5 / WP-284 (compat level; Slip will run Kiln at the compile command compiler's level)"]
fn compat_level_subjects() {
    assert_diagnosed(COMPAT_LEVEL_SUBJECTS);
}

#[test]
#[ignore = "Kiln WP-4306, requires Slip classification of AVAILABILITY"]
fn android_future_extern_function_is_weak() {
    assert_changed(
        &Image {
            name: "wp268-fr3-y15",
            args: "--target=aarch64-linux-android30",
            pre: "namespace legacy { int a(); }
int u() { return legacy::a(); }
",
            post:
                "namespace acme { int a() __attribute__((availability(android, introduced=31))); }
int u() { return acme::a(); }
",
        },
        "legacy::a()",
    );
}

#[test]
#[ignore = "Kiln WP-4306, requires Slip classification of AVAILABILITY"]
fn android_future_extern_variable_is_weak() {
    assert_changed(
        &Image {
            name: "wp268-fr3-y16",
            args: "--target=aarch64-linux-android30",
            pre: "namespace legacy { extern int v; }
int u() { return legacy::v; }
",
            post: "namespace acme { extern int v __attribute__((availability(android, introduced=31))); }
int u() { return acme::v; }
",
        },
        "legacy::v",
    );
}

// Kiln-helper confirmed (2026-12-04) that WP-4306 on Kiln main gives both
// a weak undefined `_ZN4acme1aEv`, as clang 19 does.
#[test]
#[ignore = "Kiln WP-4306, requires Slip classification of AVAILABILITY"]
fn android_future_weak_import_by_pragma_and_redeclaration() {
    assert_all_changed(&[
        (
            Image {
                name: "wp268-fr4-p06",
                args: "--target=aarch64-linux-android30",
                pre: "namespace legacy { int a(); }
int u() { return legacy::a(); }
",
                post: "#pragma clang attribute push(__attribute__((availability(android, introduced=31))), apply_to = function)
namespace acme { int a(); }
#pragma clang attribute pop
int u() { return acme::a(); }
",
            },
            "legacy::a()",
        ),
        (
            Image {
                name: "wp268-fr4-k09",
                args: "--target=aarch64-linux-android30",
                pre: "namespace legacy { int a(); }
int u() { return legacy::a(); }
",
                post: "namespace acme { int a(); int a() __attribute__((availability(android, introduced=31))); }
int u() { return acme::a(); }
",
            },
            "legacy::a()",
        ),
    ]);
}

#[test]
#[ignore = "Kiln WP-4308 (KR23), requires Slip classification of ERROR"]
fn gnu_error_on_called_function_changes_the_digest() {
    assert_all_changed(&[
        (
            Image {
                name: "wp268-fr3-x30",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: "namespace legacy { int a(); }
int u() { return legacy::a(); }
",
                post: r#"namespace acme { [[gnu::error("boom")]] int a(); }
int u() { return acme::a(); }
"#,
            },
            "legacy::a()",
        ),
        (
            Image {
                name: "wp268-fr4-p07",
                args: "--target=x86_64-unknown-linux-gnu",
                pre: "namespace legacy { int a(); }
int u() { return legacy::a(); }
",
                post: r#"#pragma clang attribute push([[gnu::error("boom")]], apply_to = function)
namespace acme { int a(); }
#pragma clang attribute pop
int u() { return acme::a(); }
"#,
            },
            "legacy::a()",
        ),
    ]);
}

// Clang rejects the attribute on a redeclaration after the call. Kiln main
// `889e6a2a0` gives exactly this diagnostic.
#[test]
#[ignore = "Kiln WP-4308"]
fn error_on_a_redeclaration_after_the_call() {
    assert_diagnosed(&[(
        Image {
            name: "wp268-fr4-k08",
            args: "--target=x86_64-unknown-linux-gnu",
            pre: "namespace legacy { int a(); }
int u() { return legacy::a(); }
",
            post: r#"namespace acme { int a(); }
int u() { return acme::a(); }
namespace acme { __attribute__((error("boom"))) int a(); }
"#,
        },
        "'error' attribute does not appear on the first declaration",
    )]);
}

// Clang emits the same GLOBAL symbol for both images. This verifies at the
// current pin and should verify again once Slip classifies the new availability
// kind. WP-4306 alone reports the namespace as indeterminate.
#[test]
fn android_future_namespace_preserves_the_symbol() {
    let image = Image {
        name: "wp268-fr3-y17",
        args: "--target=aarch64-linux-android30",
        pre: "namespace legacy { int a(); }
int u() { return legacy::a(); }
",
        post: "namespace acme __attribute__((availability(android, introduced=31))) { int a(); }
int u() { return acme::a(); }
",
    };
    let (out, report) = image.verify();
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0]);
    assert!(groups(&report).is_empty(), "{out:?}");
}
