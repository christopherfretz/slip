//! zz WP-285 re-check 1 probes (not for merge): unpinned wrong answers next to
//! the WP-285 axes. Clang 19.1.7 rejects every must-not-verify post image and
//! Slip at pin `07530ba1e` verifies all of them. Texts are Kiln main
//! `444a6c6db` at `-fclang-compat=22` where Kiln diagnoses, Clang's where Kiln
//! main still accepts (marked "Kiln main accepts").

use super::{groups, str_at, wp261_run, wp268_not_parsed};

const AA: &str = "--target=aarch64-linux-android30";
const XL: &str = "--target=x86_64-unknown-linux-gnu";
const UNAV: &str = "__attribute__((availability(android, unavailable)))";
const ERR: &str = "__attribute__((error(\"boom\")))";
const NESTED_OOL: &str = "namespace NS { template<class T> struct O { template<class U> struct I { int a(); }; }; template<class T> template<class U> @ int O<T>::I<U>::a() { return 1; } }\nint u() { return NS::O<int>::I<int>().a(); }\n";
const FN: &str = "namespace NS { @ int a() { return 1; } }\nint u() { return NS::a(); }\n";
const ALIAS_T: &str =
    "namespace NS { template<class T> using A @ = T; }\nint u() { NS::A<int> t = 1; return t; }\n";
const PSPEC_OOL: &str = "namespace NS { template<class T> struct X; template<class T> struct X<T*> { int a(); }; template<class T> @ int X<T*>::a() { return 1; } }\nint u() { return NS::X<int*>().a(); }\n";
const CTSM_OOL: &str = "namespace NS { template<class T> struct X { static int a(); }; template<class T> @ int X<T>::a() { return 1; } }\nint u() { return NS::X<int>::a(); }\n";

/// `(name, owner, target, image with NS/@, attribute, expected diagnostic)`.
const DIAGNOSED: &[(&str, &str, &str, &str, &str, &str)] = &[
    // Kiln main accepts (WP-4468 widened: other families and spellings of v1).
    ("h01-cxxclang-nested-ool-unav", "WP-4468", AA, NESTED_OOL, "[[clang::availability(android, unavailable)]]", "'a' is unavailable: not available on Android"),
    ("h02-nested-ool-sfut", "WP-4468", AA, NESTED_OOL, "__attribute__((availability(android, strict, introduced=31)))", "'a' is unavailable: introduced in Android 31 android"),
    ("h03-nested-ool-obs", "WP-4468", AA, NESTED_OOL, "__attribute__((availability(android, introduced=21, obsoleted=29)))", "'a' is unavailable: obsoleted in Android 29"),
    ("h22-cxxclang-nested-ool-obs", "WP-4468", AA, NESTED_OOL, "[[clang::availability(android, introduced=21, obsoleted=29)]]", "'a' is unavailable: obsoleted in Android 29"),
    // Kiln main accepts (WP-4468 widened: partial-specialization member, static member functions).
    ("h23-partial-spec-member-ool-unav", "WP-4468", AA, PSPEC_OOL, UNAV, "'a' is unavailable: not available on Android"),
    ("h24-ctsm-fn-ool-unav", "WP-4468", AA, CTSM_OOL, UNAV, "'a' is unavailable: not available on Android"),
    ("h31-nested-ct-static-fn-ool-unav", "WP-4468", AA, "namespace NS { template<class T> struct O { template<class U> struct I { static int a(); }; }; template<class T> template<class U> @ int O<T>::I<U>::a() { return 1; } }\nint u() { return NS::O<int>::I<int>::a(); }\n", UNAV, "'a' is unavailable: not available on Android"),
    // Kiln main accepts (new Kiln request: availability on an alias template).
    ("h26-alias-template-unav", "NEW", AA, ALIAS_T, UNAV, "'A' is unavailable: not available on Android"),
    ("h28-cxxclang-alias-template-unav", "NEW", AA, ALIAS_T, "[[clang::availability(android, unavailable)]]", "'A' is unavailable: not available on Android"),
    // Kiln main correct (WP-4306).
    ("h06-fn-unav-message", "WP-4306", AA, FN, "__attribute__((availability(android, unavailable, message=\"gone\")))", "'a' is unavailable: not available on Android - gone"),
    ("h07-fn-obs-replacement", "WP-4306", AA, FN, "__attribute__((availability(android, introduced=21, obsoleted=29, replacement=\"b\")))", "'a' is unavailable: obsoleted in Android 29"),
    ("h16-typedef-unav", "WP-4306", AA, "namespace NS { typedef int T @; }\nint u() { NS::T t = 1; return t; }\n", UNAV, "'T' is unavailable: not available on Android"),
    ("h27-alias-decl-unav", "WP-4306", AA, "namespace NS { using T @ = int; }\nint u() { NS::T t = 1; return t; }\n", UNAV, "'T' is unavailable: not available on Android"),
    ("h17-conversion-unav", "WP-4306", AA, "namespace NS { struct X { @ operator int() { return 1; } }; }\nint u() { return NS::X(); }\n", UNAV, "'operator int' is unavailable: not available on Android"),
    ("h18-operator-unav", "WP-4306", AA, "namespace NS { struct X {}; @ int operator+(X, X) { return 1; } }\nint u() { return NS::X() + NS::X(); }\n", UNAV, "'operator+' is unavailable: not available on Android"),
    ("h19-scoped-enumerator-unav", "WP-4306", AA, "namespace NS { enum class E { A @ = 1 }; }\nint u() { return (int)NS::E::A; }\n", UNAV, "'A' is unavailable: not available on Android"),
    ("h20-ctor-unav", "WP-4306", AA, "namespace NS { struct X { @ X() {} int a() { return 1; } }; }\nint u() { return NS::X().a(); }\n", UNAV, "'X' is unavailable: not available on Android"),
    ("h32-ctspec-member-ool-unav", "WP-4306", AA, "namespace NS { template<class T> struct X; template<> struct X<int> { int a(); }; @ int X<int>::a() { return 1; } }\nint u() { return NS::X<int>().a(); }\n", UNAV, "'a' is unavailable: not available on Android"),
    ("h33-scoped-enum-type-unav", "WP-4306", AA, "namespace NS { enum class @ E { A }; }\nint u() { NS::E e{}; return (int)e; }\n", UNAV, "'E' is unavailable: not available on Android"),
    ("h34-two-platforms-unav", "WP-4306", AA, FN, "__attribute__((availability(ios, introduced=10))) __attribute__((availability(android, unavailable)))", "'a' is unavailable: not available on Android"),
    // Kiln main diagnoses with `'a<int>'`; Clang names `'a'` (Kiln text defect).
    ("h35-ct-member-template-ool-unav", "WP-4306+TEXT", AA, "namespace NS { template<class T> struct X { template<class U> int a(); }; template<class T> template<class U> @ int X<T>::a() { return 1; } }\nint u() { return NS::X<int>().a<int>(); }\n", UNAV, "'a' is unavailable: not available on Android"),
    // Kiln main correct (WP-4308).
    ("h11-cxxgnu-error-nested-ool", "WP-4308", XL, NESTED_OOL, "[[gnu::error(\"boom\")]]", "'gnu::error' attribute does not appear on the first declaration"),
    ("h13-cxxgnu-warning-nested-ool", "WP-4308", XL, NESTED_OOL, "[[gnu::warning(\"boom\")]]", "'gnu::warning' attribute does not appear on the first declaration"),
    ("h14-gnu-error-nested-ool", "WP-4308", XL, NESTED_OOL, ERR, "'error' attribute does not appear on the first declaration"),
    ("h29-ctsm-fn-ool-error", "WP-4308", XL, CTSM_OOL, ERR, "'error' attribute does not appear on the first declaration"),
    ("h30-partial-spec-member-ool-error", "WP-4308", XL, PSPEC_OOL, ERR, "'error' attribute does not appear on the first declaration"),
];

/// `(name, image, attribute, groups)`: Clang and Kiln main reject the call in
/// object emission; Slip must report the changed function (WP-4308 + ERROR).
const CALLED: &[(&str, &str, &str, &[(&str, &str)])] = &[
    ("h12-cxxgnu-error-nested-inclass-called", "namespace NS { template<class T> struct O { template<class U> struct I { @ int a() { return 1; } }; }; }\nint u() { return NS::O<int>::I<int>().a(); }\n", "[[gnu::error(\"boom\")]]", &[("changed", "legacy::O::I::a()"), ("derived_changed", "legacy::O<int>::I<int>::a()")]),
    ("h21-ctor-error-called", "namespace NS { struct X { @ X() {} int a() { return 1; } }; }\nint u() { return NS::X().a(); }\n", ERR, &[("changed", "legacy::X::X()")]),
    ("h25-nested-ool-error-called-c", "namespace NS { template<class T> struct O { template<class U> struct I { @ int a(); }; }; template<class T> template<class U> int O<T>::I<U>::a() { return 1; } }\nint u() { return NS::O<int>::I<int>().a(); }\n", ERR, &[("changed", "legacy::O::I::a()"), ("derived_changed", "legacy::O<int>::I<int>::a()")]),
];

fn run(name: &str, target: &str, text: &str, attr: &str) -> (super::Out, slip_model::json::Value) {
    let pre = text.replace("NS", "legacy").replace('@', "");
    let post = text.replace("NS", "acme").replace('@', attr);
    wp261_run(
        &format!("zz285r1-{name}"),
        &[("m.cpp", &pre, &post)],
        &[("m.cpp", target)],
        "relocate legacy => :: acme",
        None,
    )
}

#[test]
#[ignore = "zz review-285r1: must not verify"]
fn zz_review285r1_diagnosed() {
    let mut failures = Vec::new();
    for &(name, owner, target, text, attr, diagnostic) in DIAGNOSED {
        let (out, report) = run(name, target, text, attr);
        if let Err(err) = wp268_not_parsed(&out, &report, diagnostic) {
            failures.push(format!("{name} [{owner}]: {}", &err[..err.len().min(160)]));
        }
    }
    assert!(failures.is_empty(), "{} of {}:\n{}", failures.len(), DIAGNOSED.len(), failures.join("\n"));
}

#[test]
#[ignore = "zz review-285r1: must not verify (WP-4308 + ERROR)"]
fn zz_review285r1_called() {
    let mut failures = Vec::new();
    for &(name, text, attr, expected) in CALLED {
        let (out, report) = run(name, XL, text, attr);
        let got = groups(&report);
        let ok = out.code() == Some(1)
            && str_at(&report, "verdict") == "not_verified"
            && got.iter().map(|(k, n)| (k.as_str(), n.as_str())).eq(expected.iter().copied());
        if !ok {
            failures.push(format!("{name}: verdict {}, groups {got:?}", str_at(&report, "verdict")));
        }
    }
    assert!(failures.is_empty(), "{} of {}:\n{}", failures.len(), CALLED.len(), failures.join("\n"));
}

/// Controls: Clang and both Kiln lanes accept with equal symbols; Slip verifies.
#[test]
fn zz_review285r1_controls_verify() {
    for (name, target, text, attr) in [
        ("h04-nested-ool-unav-linux-ctl", XL, NESTED_OOL, UNAV),
        ("h05-nested-ool-ios-ctl", AA, NESTED_OOL, "__attribute__((availability(ios, unavailable)))"),
        ("h36-pspec-ool-unav-linux-ctl", XL, PSPEC_OOL, UNAV),
        ("h37-alias-template-unav-unused-ctl", AA, "namespace NS { template<class T> using A @ = T; }\nint u() { return 1; }\n", UNAV),
    ] {
        let (out, report) = run(name, target, text, attr);
        assert_eq!(out.code(), Some(0), "{name}: {out:?}");
        assert_eq!(str_at(&report, "verdict"), "verified", "{name}");
        assert!(groups(&report).is_empty(), "{name}");
    }
}
