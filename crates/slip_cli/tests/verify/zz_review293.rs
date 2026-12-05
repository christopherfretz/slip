//! zz review-293 probes (not for merge).

use super::{groups, str_at, wp261_run};

const XL: &str = "--target=x86_64-unknown-linux-gnu";
const DEP: &str = "__attribute__((deprecated))";

fn run(name: &str, target: &str, text: &str, attr: &str) -> (super::Out, slip_model::json::Value) {
    let pre = text.replace("NS", "legacy").replace('@', "");
    let post = text.replace("NS", "acme").replace('@', attr);
    wp261_run(&format!("zz293-{name}"), &[("m.cpp", &pre, &post)], &[("m.cpp", target)], "relocate legacy => :: acme", None)
}

/// R-1: the three CALLED pins' exact groups, through a compiling `deprecated`
/// surrogate at the same placement. Today nothing running binds them.
#[test]
fn zz_review293_called_group_surrogates() {
    let cases: &[(&str, &str, &[(&str, &str)])] = &[
        ("h12", "namespace NS { template<class T> struct O { template<class U> struct I { @ int a() { return 1; } }; }; }\nint u() { return NS::O<int>::I<int>().a(); }\n",
         &[("changed", "legacy::O::I::a()"), ("derived_changed", "legacy::O<int>::I<int>::a()")]),
        ("h21", "namespace NS { struct X { @ X() {} int a() { return 1; } }; }\nint u() { return NS::X().a(); }\n",
         &[("changed", "legacy::X::X()")]),
        ("h25", "namespace NS { template<class T> struct O { template<class U> struct I { @ int a(); }; }; template<class T> template<class U> int O<T>::I<U>::a() { return 1; } }\nint u() { return NS::O<int>::I<int>().a(); }\n",
         &[("changed", "legacy::O::I::a()"), ("derived_changed", "legacy::O<int>::I<int>::a()")]),
    ];
    let mut bad = Vec::new();
    for &(name, text, expected) in cases {
        let (out, report) = run(name, XL, text, DEP);
        let got = groups(&report);
        let ok = out.code() == Some(1) && str_at(&report, "verdict") == "not_verified"
            && got.iter().map(|(k, n)| (k.as_str(), n.as_str())).eq(expected.iter().copied());
        if !ok { bad.push(format!("{name}: {} {got:?}", str_at(&report, "verdict"))); }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// R-2: each WP-293 control separately (the PR's test stops at the first).
#[test]
fn zz_review293_controls_each() {
    const NESTED_OOL: &str = "namespace NS { template<class T> struct O { template<class U> struct I { int a(); }; }; template<class T> template<class U> @ int O<T>::I<U>::a() { return 1; } }\nint u() { return NS::O<int>::I<int>().a(); }\n";
    const PSPEC_OOL: &str = "namespace NS { template<class T> struct X; template<class T> struct X<T*> { int a(); }; template<class T> @ int X<T*>::a() { return 1; } }\nint u() { return NS::X<int*>().a(); }\n";
    const UNAV: &str = "__attribute__((availability(android, unavailable)))";
    const AA: &str = "--target=aarch64-linux-android30";
    let mut bad = Vec::new();
    for (name, target, text, attr) in [
        ("h04", XL, NESTED_OOL, UNAV),
        ("h05", AA, NESTED_OOL, "__attribute__((availability(ios, unavailable)))"),
        ("h36", XL, PSPEC_OOL, UNAV),
        ("h37", AA, "namespace NS { template<class T> using A @ = T; }\nint u() { return 1; }\n", UNAV),
    ] {
        let (out, report) = run(name, target, text, attr);
        if !(out.code() == Some(0) && str_at(&report, "verdict") == "verified" && groups(&report).is_empty()) {
            bad.push(format!("{name}: {} {:?}", str_at(&report, "verdict"), groups(&report)));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
