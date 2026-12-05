//! Unique review e inputs. Source locators refer to Git object `484806d6d`.

use super::{Variant, f, f_if, pin, pin_with_bound, pin_with_check};

// crates/slip_refactor/tests/zz_review194e.rs:299
#[test]
fn wp194_e_e1_four_observers() {
    pin_with_bound(
        &Variant {
            class: "raw-e",
            name: "e1-four-observers",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "c.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n",
                ),
                (
                    "dep/d.h",
                    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n",
                ),
                (
                    "b.h",
                    "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n#ifdef B\ninline int n() { return 5; }\n#endif\n#ifdef C\ninline int o() { return 6; }\n#endif\n} }\n",
                ),
                (
                    "chk.h",
                    "#include \"a.h\"\n#if defined(A) || defined(B) || defined(C)\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#if !defined(A) && !defined(B) && !defined(C)\n#include \"c.h\"\n#endif\n",
                ),
                ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
                ("b.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
                ("c.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
                ("d.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
            ],
            views: Some(&[
                ("a.cpp", &["-DA"]),
                ("b.cpp", &["-DB"]),
                ("c.cpp", &["-DC"]),
                ("d.cpp", &[]),
            ]),
            include: &["chk.h"],
            checks: &[
                f("legacy::v1::s()", "s"),
                f_if("legacy::v1::m()", "m", "A"),
                f_if("legacy::v1::n()", "n", "B"),
                f_if("legacy::v1::o()", "o", "C"),
                f("legacy::v1::m3()", "m3"),
            ],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194e.rs:309
#[test]
fn wp194_e_e2_root_moves_in_one_allstayers_in_other() {
    pin_with_bound(
        &Variant {
            class: "raw-e",
            name: "e2-root-moves-in-one-allstayers-in-other",
            policy: "stay legacy::v1::s()\nstay legacy::v1::s2()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "c.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n",
                ),
                (
                    "dep/d.h",
                    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n",
                ),
                (
                    "b.h",
                    "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\ninline int s2() { return 8; }\n} }\n",
                ),
                (
                    "chk.h",
                    "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n",
                ),
                ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
                ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["chk.h"],
            checks: &[
                f("legacy::v1::s()", "s"),
                f("legacy::v1::s2()", "s2"),
                f_if("legacy::v1::m()", "m", "A"),
                f("legacy::v1::m3()", "m3"),
            ],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\nstay legacy::v1::s2\n",
    );
}

// crates/slip_refactor/tests/zz_review194e.rs:319
// The planner accepts; both Clang views reject the new first-opening order.
#[test]
fn wp194_e_e3_readonly_first_inline() {
    pin_with_check(
        &Variant {
            class: "raw-e",
            name: "e3-readonly-first-inline",
            policy: "",
            files: &[
                (
                    "dep/r.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 { inline int r() { return 9; } } }\n",
                ),
                (
                    "dep/d.h",
                    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include <r.h>\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n",
                ),
                ("a.cpp", "#include \"b.h\"\n#include <d.h>\n"),
                ("b.cpp", "#include \"b.h\"\n#include <d.h>\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["b.h", "d.h"],
            checks: &[f_if("legacy::v1::m()", "m", "A")],
            pre_ill_formed: false,
        },
        "inline auto zz_r = &legacy::v1::r;\n",
    );
}

// crates/slip_refactor/tests/zz_review194e.rs:329
#[test]
fn wp194_e_e4a_culprit_in_file_included_in_root() {
    pin_with_bound(
        &Variant {
            class: "raw-e",
            name: "e4a-culprit-in-file-included-in-root",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "c.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n",
                ),
                (
                    "dep/d.h",
                    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n",
                ),
                ("inner.h", "namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n"),
                ("b.h", "#pragma once\nnamespace legacy {\n#include \"inner.h\"\n}\n"),
                (
                    "chk.h",
                    "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n",
                ),
                ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
                ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["chk.h"],
            checks: &[
                f("legacy::v1::s()", "s"),
                f_if("legacy::v1::m()", "m", "A"),
                f("legacy::v1::m3()", "m3"),
            ],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194e.rs:339
#[test]
fn wp194_e_e4b_culprit_opening_from_macro_in_other_file() {
    pin_with_bound(
        &Variant {
            class: "raw-e",
            name: "e4b-culprit-opening-from-macro-in-other-file",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "c.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n",
                ),
                (
                    "dep/d.h",
                    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n",
                ),
                ("mac.h", "#pragma once\n#define OPEN_V1 namespace v1 {\n"),
                (
                    "b.h",
                    "#pragma once\n#include \"mac.h\"\nnamespace legacy { OPEN_V1\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n",
                ),
                (
                    "chk.h",
                    "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n",
                ),
                ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
                ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["chk.h"],
            checks: &[
                f("legacy::v1::s()", "s"),
                f_if("legacy::v1::m()", "m", "A"),
                f("legacy::v1::m3()", "m3"),
            ],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194e.rs:384
#[test]
fn wp194_e_w2a_inline_root_mixed_pinned() {
    pin(
        &Variant {
            class: "raw-e",
            name: "w2a-inline-root-mixed-pinned",
            policy: "stay legacy::s()\nstay legacy::m()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\ninline namespace legacy {\ninline int m() { return 1; }\ninline int s() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::m()", "m"), f("legacy::s()", "s")],
            pre_ill_formed: false,
        },
        Some(("legacy", "acme::v2")),
    );
}

// crates/slip_refactor/tests/zz_review194e.rs:387
#[test]
fn wp194_e_w2b_attr_in_one_view_pinned() {
    pin(
        &Variant {
            class: "raw-e",
            name: "w2b-attr-in-one-view-pinned",
            policy: "stay legacy::s()\nstay legacy::m()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#ifdef A\n#define ATTR [[deprecated]]\n#else\n#define ATTR\n#endif\nnamespace ATTR legacy {\ninline int m() { return 1; }\ninline int s() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
                ("b.cpp", "#include \"a.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["a.h"],
            checks: &[f("legacy::m()", "m"), f("legacy::s()", "s")],
            pre_ill_formed: false,
        },
        Some(("legacy", "acme::v2")),
    );
}

/// Carries the pinned W2a case from re-check 1's
/// `zz_w2_shapes_under_single_component_rule`.
#[test]
fn wp194_e_w2a_inline_root_mixed_pinned_single_component() {
    pin(
        &Variant {
            class: "raw-e",
            name: "w2a-inline-root-mixed-pinned-single-component",
            policy: "stay legacy::s()\nstay legacy::m()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\ninline namespace legacy {\ninline int m() { return 1; }\ninline int s() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::m()", "m"), f("legacy::s()", "s")],
            pre_ill_formed: false,
        },
        None,
    );
}

/// Carries the pinned W2b case from re-check 1's
/// `zz_w2_shapes_under_single_component_rule`.
#[test]
fn wp194_e_w2b_attr_in_one_view_pinned_single_component() {
    pin(
        &Variant {
            class: "raw-e",
            name: "w2b-attr-in-one-view-pinned-single-component",
            policy: "stay legacy::s()\nstay legacy::m()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#ifdef A\n#define ATTR [[deprecated]]\n#else\n#define ATTR\n#endif\nnamespace ATTR legacy {\ninline int m() { return 1; }\ninline int s() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
                ("b.cpp", "#include \"a.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["a.h"],
            checks: &[f("legacy::m()", "m"), f("legacy::s()", "s")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194e.rs:413
#[test]
fn wp194_e_e6x_only_x_pinned() {
    pin_with_bound(
        &Variant {
            class: "raw-e",
            name: "e6x-only-x-pinned",
            policy: "stay legacy::v1::s()\nstay legacy::x()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "c.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n",
                ),
                (
                    "dep/d.h",
                    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n",
                ),
                (
                    "b.h",
                    "#pragma once\nnamespace legacy {\ninline int x() { return 7; }\nnamespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n}\n",
                ),
                (
                    "chk.h",
                    "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n",
                ),
                ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
                ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["chk.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::x()", "x"),
                f_if("legacy::v1::m()", "v1::m", "A"),
                f("legacy::v1::m3()", "v1::m3"),
            ],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\nstay legacy::x()\n",
    );
}

// crates/slip_refactor/tests/zz_review194e.rs:422
#[test]
fn wp194_e_e6m_only_m_pinned() {
    pin_with_bound(
        &Variant {
            class: "raw-e",
            name: "e6m-only-m-pinned",
            policy: "stay legacy::v1::s()\nstay legacy::v1::m()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "c.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n",
                ),
                (
                    "dep/d.h",
                    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n",
                ),
                (
                    "b.h",
                    "#pragma once\nnamespace legacy {\ninline int x() { return 7; }\nnamespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n}\n",
                ),
                (
                    "chk.h",
                    "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n",
                ),
                ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
                ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["chk.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::x()", "x"),
                f_if("legacy::v1::m()", "v1::m", "A"),
                f("legacy::v1::m3()", "v1::m3"),
            ],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\nstay legacy::v1::m\n",
    );
}

// crates/slip_refactor/tests/zz_review194e.rs:432
#[test]
fn wp194_e_e8_two_roots_one_anchor() {
    pin_with_bound(
        &Variant {
            class: "raw-e",
            name: "e8-two-roots-one-anchor",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "dep/d.h",
                    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n",
                ),
                (
                    "mac.h",
                    "#pragma once\n#define TWO_V1 namespace legacy { namespace v1 { } } namespace legacy { namespace v1 { inline int m() { return 2; } } }\n",
                ),
                ("b.h", "#pragma once\n#include \"mac.h\"\nTWO_V1\n"),
                ("a.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n"),
            ],
            views: None,
            include: &["a.h", "b.h", "d.h"],
            checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194e.rs:452
#[test]
fn wp194_e_dbg_e6_m_pinned_both() {
    pin_with_bound(
        &Variant {
            class: "raw-e",
            name: "dbg-e6-m-pinned-both",
            policy: "stay legacy::v1::s()\nstay legacy::v1::m()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "c.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n",
                ),
                (
                    "dep/d.h",
                    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n",
                ),
                (
                    "b.h",
                    "#pragma once\nnamespace legacy {\ninline int x() { return 7; }\nnamespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
                ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\nstay legacy::v1::m\n",
    );
}

// crates/slip_refactor/tests/zz_review194e.rs:453
#[test]
fn wp194_e_dbg_e6_m_pinned_a() {
    pin_with_bound(
        &Variant {
            class: "raw-e",
            name: "dbg-e6-m-pinned-a",
            policy: "stay legacy::v1::s()\nstay legacy::v1::m()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "c.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n",
                ),
                (
                    "dep/d.h",
                    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n",
                ),
                (
                    "b.h",
                    "#pragma once\nnamespace legacy {\ninline int x() { return 7; }\nnamespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
                ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"])]),
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\nstay legacy::v1::m\n",
    );
}

// crates/slip_refactor/tests/zz_review194e.rs:454
#[test]
fn wp194_e_dbg_e6_m_pinned_b() {
    let variant = Variant {
        class: "raw-e",
        name: "dbg-e6-m-pinned-b",
        policy: "stay legacy::v1::s()\nstay legacy::v1::m()\n",
        files: &[
            (
                "a.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
            ),
            (
                "c.h",
                "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n",
            ),
            (
                "dep/d.h",
                "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n",
            ),
            (
                "b.h",
                "#pragma once\nnamespace legacy {\ninline int x() { return 7; }\nnamespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n}\n",
            ),
            ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
            ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
        ],
        views: Some(&[("b.cpp", &[])]),
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    };
    pin(&variant, None);
    // Observer B does not declare m. The s-only witness is dbg-e6-nothing-b-bound.
    let absent = Variant {
        name: "dbg-e6-m-pinned-b-absent-m",
        policy: "stay legacy::v1::s\nstay legacy::v1::m\n",
        ..variant
    };
    pin(&absent, None);
}

// crates/slip_refactor/tests/zz_review194e.rs:455
#[test]
fn wp194_e_dbg_e6_nothing_b() {
    pin_with_bound(
        &Variant {
            class: "raw-e",
            name: "dbg-e6-nothing-b",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "c.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n",
                ),
                (
                    "dep/d.h",
                    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n",
                ),
                (
                    "b.h",
                    "#pragma once\nnamespace legacy {\ninline int x() { return 7; }\nnamespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
                ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
            ],
            views: Some(&[("b.cpp", &[])]),
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194e.rs:463
#[test]
fn wp194_e_e10_mover_in_file_included_in_culprit() {
    pin_with_bound(
        &Variant {
            class: "raw-e",
            name: "e10-mover-in-file-included-in-culprit",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "c.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n",
                ),
                (
                    "dep/d.h",
                    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n",
                ),
                ("inner.h", "#ifdef A\ninline int m() { return 2; }\n#endif\n"),
                (
                    "b.h",
                    "#pragma once\nnamespace legacy { namespace v1 {\n#include \"inner.h\"\n} }\n",
                ),
                (
                    "chk.h",
                    "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n",
                ),
                ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
                ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["chk.h"],
            checks: &[
                f("legacy::v1::s()", "s"),
                f_if("legacy::v1::m()", "m", "A"),
                f("legacy::v1::m3()", "m3"),
            ],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194e.rs:474
#[test]
fn wp194_e_e11_nested_form_culprit() {
    pin_with_bound(
        &Variant {
            class: "raw-e",
            name: "e11-nested-form-culprit",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "c.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n",
                ),
                (
                    "dep/d.h",
                    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n",
                ),
                (
                    "b.h",
                    "#pragma once\nnamespace legacy::v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n",
                ),
                (
                    "chk.h",
                    "#include \"a.h\"\n#ifdef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifndef A\n#include \"c.h\"\n#endif\n",
                ),
                ("a.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
                ("b.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["chk.h"],
            checks: &[
                f("legacy::v1::s()", "s"),
                f_if("legacy::v1::m()", "m", "A"),
                f("legacy::v1::m3()", "m3"),
            ],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}
