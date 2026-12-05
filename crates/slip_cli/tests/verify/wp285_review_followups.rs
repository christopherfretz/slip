//! WP-293 follow-ups from the WP-285 re-check 1 at `f8796e9b7`.

use super::super::{wp261_run, wp268_not_parsed};
use super::{expect_changed_groups, wp291_expect_unaccounted_attr};
use std::collections::{BTreeMap, BTreeSet};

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

struct DiagnosticPin {
    name: &'static str,
    owner: &'static str,
    target: &'static str,
    source: &'static str,
    attribute: &'static str,
    diagnostic: &'static str,
}

const DIAGNOSED: &[DiagnosticPin] = &[
    // Kiln main accepts (WP-4468 widened: other families and spellings of v1).
    DiagnosticPin {
        name: "h01-cxxclang-nested-ool-unav",
        owner: "WP-4468",
        target: AA,
        source: NESTED_OOL,
        attribute: "[[clang::availability(android, unavailable)]]",
        diagnostic: "'a' is unavailable: not available on Android",
    },
    DiagnosticPin {
        name: "h02-nested-ool-sfut",
        owner: "WP-4468",
        target: AA,
        source: NESTED_OOL,
        attribute: "__attribute__((availability(android, strict, introduced=31)))",
        diagnostic: "'a' is unavailable: introduced in Android 31 android",
    },
    DiagnosticPin {
        name: "h03-nested-ool-obs",
        owner: "WP-4468",
        target: AA,
        source: NESTED_OOL,
        attribute: "__attribute__((availability(android, introduced=21, obsoleted=29)))",
        diagnostic: "'a' is unavailable: obsoleted in Android 29",
    },
    DiagnosticPin {
        name: "h22-cxxclang-nested-ool-obs",
        owner: "WP-4468",
        target: AA,
        source: NESTED_OOL,
        attribute: "[[clang::availability(android, introduced=21, obsoleted=29)]]",
        diagnostic: "'a' is unavailable: obsoleted in Android 29",
    },
    // Kiln main accepts (WP-4468 widened: partial-specialization member, static member functions).
    DiagnosticPin {
        name: "h23-partial-spec-member-ool-unav",
        owner: "WP-4468",
        target: AA,
        source: PSPEC_OOL,
        attribute: UNAV,
        diagnostic: "'a' is unavailable: not available on Android",
    },
    DiagnosticPin {
        name: "h24-ctsm-fn-ool-unav",
        owner: "WP-4468",
        target: AA,
        source: CTSM_OOL,
        attribute: UNAV,
        diagnostic: "'a' is unavailable: not available on Android",
    },
    DiagnosticPin {
        name: "h31-nested-ct-static-fn-ool-unav",
        owner: "WP-4468",
        target: AA,
        source: "namespace NS { template<class T> struct O { template<class U> struct I { static int a(); }; }; template<class T> template<class U> @ int O<T>::I<U>::a() { return 1; } }\nint u() { return NS::O<int>::I<int>::a(); }\n",
        attribute: UNAV,
        diagnostic: "'a' is unavailable: not available on Android",
    },
    // Kiln main accepts (WP-4486: availability on an alias template).
    DiagnosticPin {
        name: "h26-alias-template-unav",
        owner: "WP-4486",
        target: AA,
        source: ALIAS_T,
        attribute: UNAV,
        diagnostic: "'A' is unavailable: not available on Android",
    },
    DiagnosticPin {
        name: "h28-cxxclang-alias-template-unav",
        owner: "WP-4486",
        target: AA,
        source: ALIAS_T,
        attribute: "[[clang::availability(android, unavailable)]]",
        diagnostic: "'A' is unavailable: not available on Android",
    },
    // Kiln main correct (WP-4306).
    DiagnosticPin {
        name: "h06-fn-unav-message",
        owner: "WP-4306",
        target: AA,
        source: FN,
        attribute: "__attribute__((availability(android, unavailable, message=\"gone\")))",
        diagnostic: "'a' is unavailable: not available on Android - gone",
    },
    DiagnosticPin {
        name: "h07-fn-obs-replacement",
        owner: "WP-4306",
        target: AA,
        source: FN,
        attribute: "__attribute__((availability(android, introduced=21, obsoleted=29, replacement=\"b\")))",
        diagnostic: "'a' is unavailable: obsoleted in Android 29",
    },
    DiagnosticPin {
        name: "h16-typedef-unav",
        owner: "WP-4306",
        target: AA,
        source: "namespace NS { typedef int T @; }\nint u() { NS::T t = 1; return t; }\n",
        attribute: UNAV,
        diagnostic: "'T' is unavailable: not available on Android",
    },
    DiagnosticPin {
        name: "h27-alias-decl-unav",
        owner: "WP-4306",
        target: AA,
        source: "namespace NS { using T @ = int; }\nint u() { NS::T t = 1; return t; }\n",
        attribute: UNAV,
        diagnostic: "'T' is unavailable: not available on Android",
    },
    DiagnosticPin {
        name: "h17-conversion-unav",
        owner: "WP-4306",
        target: AA,
        source: "namespace NS { struct X { @ operator int() { return 1; } }; }\nint u() { return NS::X(); }\n",
        attribute: UNAV,
        diagnostic: "'operator int' is unavailable: not available on Android",
    },
    DiagnosticPin {
        name: "h18-operator-unav",
        owner: "WP-4306",
        target: AA,
        source: "namespace NS { struct X {}; @ int operator+(X, X) { return 1; } }\nint u() { return NS::X() + NS::X(); }\n",
        attribute: UNAV,
        diagnostic: "'operator+' is unavailable: not available on Android",
    },
    DiagnosticPin {
        name: "h19-scoped-enumerator-unav",
        owner: "WP-4306",
        target: AA,
        source: "namespace NS { enum class E { A @ = 1 }; }\nint u() { return (int)NS::E::A; }\n",
        attribute: UNAV,
        diagnostic: "'A' is unavailable: not available on Android",
    },
    DiagnosticPin {
        name: "h20-ctor-unav",
        owner: "WP-4306",
        target: AA,
        source: "namespace NS { struct X { @ X() {} int a() { return 1; } }; }\nint u() { return NS::X().a(); }\n",
        attribute: UNAV,
        diagnostic: "'X' is unavailable: not available on Android",
    },
    DiagnosticPin {
        name: "h32-ctspec-member-ool-unav",
        owner: "WP-4306",
        target: AA,
        source: "namespace NS { template<class T> struct X; template<> struct X<int> { int a(); }; @ int X<int>::a() { return 1; } }\nint u() { return NS::X<int>().a(); }\n",
        attribute: UNAV,
        diagnostic: "'a' is unavailable: not available on Android",
    },
    DiagnosticPin {
        name: "h33-scoped-enum-type-unav",
        owner: "WP-4306",
        target: AA,
        source: "namespace NS { enum class @ E { A }; }\nint u() { NS::E e{}; return (int)e; }\n",
        attribute: UNAV,
        diagnostic: "'E' is unavailable: not available on Android",
    },
    DiagnosticPin {
        name: "h34-two-platforms-unav",
        owner: "WP-4306",
        target: AA,
        source: FN,
        attribute: "__attribute__((availability(ios, introduced=10))) __attribute__((availability(android, unavailable)))",
        diagnostic: "'a' is unavailable: not available on Android",
    },
    // Kiln main diagnoses with `'a<int>'`; Clang names `'a'` (Kiln text defect).
    DiagnosticPin {
        name: "h35-ct-member-template-ool-unav",
        owner: "WP-4306",
        target: AA,
        source: "namespace NS { template<class T> struct X { template<class U> int a(); }; template<class T> template<class U> @ int X<T>::a() { return 1; } }\nint u() { return NS::X<int>().a<int>(); }\n",
        attribute: UNAV,
        diagnostic: "'a' is unavailable: not available on Android",
    },
    // Kiln main correct (WP-4308).
    DiagnosticPin {
        name: "h11-cxxgnu-error-nested-ool",
        owner: "WP-4308",
        target: XL,
        source: NESTED_OOL,
        attribute: "[[gnu::error(\"boom\")]]",
        diagnostic: "'gnu::error' attribute does not appear on the first declaration",
    },
    DiagnosticPin {
        name: "h13-cxxgnu-warning-nested-ool",
        owner: "WP-4308",
        target: XL,
        source: NESTED_OOL,
        attribute: "[[gnu::warning(\"boom\")]]",
        diagnostic: "'gnu::warning' attribute does not appear on the first declaration",
    },
    DiagnosticPin {
        name: "h14-gnu-error-nested-ool",
        owner: "WP-4308",
        target: XL,
        source: NESTED_OOL,
        attribute: ERR,
        diagnostic: "'error' attribute does not appear on the first declaration",
    },
    DiagnosticPin {
        name: "h29-ctsm-fn-ool-error",
        owner: "WP-4308",
        target: XL,
        source: CTSM_OOL,
        attribute: ERR,
        diagnostic: "'error' attribute does not appear on the first declaration",
    },
    DiagnosticPin {
        name: "h30-partial-spec-member-ool-error",
        owner: "WP-4308",
        target: XL,
        source: PSPEC_OOL,
        attribute: ERR,
        diagnostic: "'error' attribute does not appear on the first declaration",
    },
];

struct CalledPin {
    name: &'static str,
    source: &'static str,
    attribute: &'static str,
    findings: &'static [(&'static str, &'static str)],
}

/// Clang and Kiln reject these calls during object emission. Slip is expected
/// to report the named primary and derived findings where applicable.
const CALLED: &[CalledPin] = &[
    CalledPin {
        name: "h12-cxxgnu-error-nested-inclass-called",
        source: "namespace NS { template<class T> struct O { template<class U> struct I { @ int a() { return 1; } }; }; }\nint u() { return NS::O<int>::I<int>().a(); }\n",
        attribute: "[[gnu::error(\"boom\")]]",
        findings: &[
            ("changed", "legacy::O::I::a()"),
            ("derived_changed", "legacy::O<int>::I<int>::a()"),
        ],
    },
    CalledPin {
        name: "h21-ctor-error-called",
        source: "namespace NS { struct X { @ X() {} int a() { return 1; } }; }\nint u() { return NS::X().a(); }\n",
        attribute: ERR,
        findings: &[("changed", "legacy::X::X()")],
    },
    CalledPin {
        name: "h25-nested-ool-error-called-c",
        source: "namespace NS { template<class T> struct O { template<class U> struct I { @ int a(); }; }; template<class T> template<class U> int O<T>::I<U>::a() { return 1; } }\nint u() { return NS::O<int>::I<int>().a(); }\n",
        attribute: ERR,
        findings: &[
            ("changed", "legacy::O::I::a()"),
            ("derived_changed", "legacy::O<int>::I<int>::a()"),
        ],
    },
];

const NESTED_FINDINGS: &[(&str, &str)] = &[
    ("indeterminate", "legacy::O::I::a()"),
    ("derived_indeterminate", "legacy::O::I::a()::<operands>"),
    ("derived_indeterminate", "legacy::O<int>::I<int>::a()"),
];

struct Control {
    name: &'static str,
    target: &'static str,
    source: &'static str,
    attribute: &'static str,
    findings: &'static [(&'static str, &'static str)],
}

const CONTROLS: &[Control] = &[
    Control {
        name: "h04-nested-ool-unav-linux-ctl",
        target: XL,
        source: NESTED_OOL,
        attribute: UNAV,
        findings: NESTED_FINDINGS,
    },
    Control {
        name: "h05-nested-ool-ios-ctl",
        target: AA,
        source: NESTED_OOL,
        attribute: "__attribute__((availability(ios, unavailable)))",
        findings: NESTED_FINDINGS,
    },
    Control {
        name: "h36-pspec-ool-unav-linux-ctl",
        target: XL,
        source: PSPEC_OOL,
        attribute: UNAV,
        findings: &[
            ("indeterminate", "legacy::X<type-parameter-0-0 *>::a()"),
            ("derived_indeterminate", "legacy::X<int *>::a()"),
            ("derived_indeterminate", "legacy::X<type-parameter-0-0 *>::a()::<operands>"),
        ],
    },
    Control {
        name: "h37-alias-template-unav-unused-ctl",
        target: AA,
        source: "namespace NS { template<class T> using A @ = T; }\nint u() { return 1; }\n",
        attribute: UNAV,
        findings: &[("indeterminate", "legacy::A")],
    },
];

fn run(
    name: &str,
    target: &str,
    text: &str,
    attr: &str,
) -> (super::super::Out, slip_model::json::Value) {
    let pre = text.replace("NS", "legacy").replace('@', "");
    let post = text.replace("NS", "acme").replace('@', attr);
    wp261_run(
        &format!("wp293-{name}"),
        &[("m.cpp", &pre, &post)],
        &[("m.cpp", target)],
        "relocate legacy => :: acme",
        None,
    )
}

fn run_diagnosed(owner: &str) {
    let mut failures = Vec::new();
    let mut cases = 0;
    for pin in DIAGNOSED.iter().filter(|pin| pin.owner == owner) {
        cases += 1;
        let (out, report) = run(pin.name, pin.target, pin.source, pin.attribute);
        if let Err(err) = wp268_not_parsed(&out, &report, pin.diagnostic) {
            failures.push(format!("{}: {err}", pin.name));
        }
    }
    assert!(cases > 0, "{owner}");
    assert!(
        failures.is_empty(),
        "{owner}: {} of {cases}:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
#[ignore = "Kiln WP-4468"]
fn wp293_wp4468_out_of_line_template_availability() {
    run_diagnosed("WP-4468");
}

#[test]
#[ignore = "Kiln WP-4486"]
fn wp293_wp4486_alias_template_availability() {
    run_diagnosed("WP-4486");
}

#[test]
#[ignore = "Kiln WP-4306; h35 also needs the WP-4487 diagnostic text"]
fn wp293_wp4306_additional_availability_subjects() {
    run_diagnosed("WP-4306");
}

#[test]
#[ignore = "Kiln WP-4308"]
fn wp293_wp4308_out_of_line_error_and_warning() {
    run_diagnosed("WP-4308");
}

#[test]
#[ignore = "Kiln WP-4308, requires Slip classification of ERROR"]
fn wp293_wp4308_called_errors_name_the_exact_groups() {
    run_called_pins(None);
}

fn run_called_pins(attribute: Option<&str>) {
    let mut failures = Vec::new();
    for pin in CALLED {
        let (out, report) = run(pin.name, XL, pin.source, attribute.unwrap_or(pin.attribute));
        if let Err(err) = expect_changed_groups(&out, &report, pin.findings) {
            failures.push(format!("{}: {err}", pin.name));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {}:\n{}",
        failures.len(),
        CALLED.len(),
        failures.join("\n")
    );
}

#[test]
fn wp293_called_group_surrogates() {
    run_called_pins(Some("__attribute__((deprecated))"));
}

#[test]
fn wp293_control_images_refuse_unaccounted_availability() {
    let mut failures = Vec::new();
    for pin in CONTROLS {
        let (out, report) = run(pin.name, pin.target, pin.source, pin.attribute);
        if let Err(err) = wp291_expect_unaccounted_attr(&out, &report, pin.findings) {
            failures.push(format!("{}: {err}", pin.name));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {}:\n{}",
        failures.len(),
        CONTROLS.len(),
        failures.join("\n")
    );
}

#[test]
fn wp293_review_pin_inventory() {
    let mut counts = BTreeMap::new();
    let mut names = BTreeSet::new();
    for pin in DIAGNOSED {
        *counts.entry(pin.owner).or_insert(0) += 1;
        assert!(names.insert(pin.name), "duplicate case {}", pin.name);
    }
    assert_eq!(
        counts,
        BTreeMap::from([("WP-4306", 12), ("WP-4308", 5), ("WP-4468", 7), ("WP-4486", 2)])
    );
    assert_eq!(CALLED.len(), 3);
    assert_eq!(CONTROLS.len(), 4);
    for name in CALLED.iter().map(|pin| pin.name).chain(CONTROLS.iter().map(|pin| pin.name)) {
        assert!(names.insert(name), "duplicate case {name}");
    }
}
