//! Unique review c inputs. Source locators refer to Git object `69a766848`.

use super::{Variant, f, f_if, pin, pin_with_bound};

// crates/slip_refactor/tests/zz_review194c.rs:319
#[test]
fn wp194_c_d3_depth2_include_redefines() {
    pin(
        &Variant {
            class: "raw-c",
            name: "d3-depth2-include-redefines",
            policy: "stay legacy::v1::s()\n",
            files: &[
                ("c.h", "#undef NS1\n#define NS1 v2\n"),
                ("b.h", "#include \"c.h\"\n"),
                (
                    "a.h",
                    "#pragma once\n#define NS1 v1\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n#include \"b.h\"\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#undef NS1\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:332
#[test]
fn wp194_c_d3b_depth3_include_redefines() {
    pin(
        &Variant {
            class: "raw-c",
            name: "d3b-depth3-include-redefines",
            policy: "stay legacy::v1::s()\n",
            files: &[
                ("d.h", "#undef NS1\n#define NS1 v2\n"),
                ("c.h", "#pragma once\n#include \"d.h\"\n"),
                ("b.h", "#include \"c.h\"\n"),
                (
                    "a.h",
                    "#pragma once\n#define NS1 v1\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n#include \"b.h\"\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#undef NS1\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:346
#[test]
fn wp194_c_d4a_push_without_pop() {
    pin(
        &Variant {
            class: "raw-c",
            name: "d4a-push-without-pop",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define VIS __attribute__((visibility(\"hidden\")))\nnamespace VIS legacy {\ninline int m() { return 0; }\n#pragma push_macro(\"VIS\")\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:357
#[test]
fn wp194_c_d4b_pop_then_redefine() {
    pin(
        &Variant {
            class: "raw-c",
            name: "d4b-pop-then-redefine",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define NS1 v0\n#pragma push_macro(\"NS1\")\n#undef NS1\n#define NS1 v1\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n#pragma pop_macro(\"NS1\")\n#undef NS1\n#define NS1 v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#undef NS1\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:368
#[test]
fn wp194_c_d4c_push_pop_same() {
    pin(
        &Variant {
            class: "raw-c",
            name: "d4c-push-pop-same",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define NS1 v1\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n#pragma push_macro(\"NS1\")\n#undef NS1\n#define NS1 v9\n#pragma pop_macro(\"NS1\")\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#undef NS1\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:405
#[test]
fn wp194_c_d6a_file_builtin() {
    pin(
        &Variant {
            class: "raw-c",
            name: "d6a-file-builtin",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace [[deprecated(__FILE__)]] legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:415
#[test]
fn wp194_c_d6b_counter_builtin() {
    pin(
        &Variant {
            class: "raw-c",
            name: "d6b-counter-builtin",
            policy: "stay legacy::v0::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define CAT2(a, b) a##b\n#define CAT(a, b) CAT2(a, b)\nnamespace legacy::CAT(v, __COUNTER__) {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::v0::s()", "v0::s"),
                f("legacy::v0::m()", "v0::m"),
                f("legacy::v0::m2()", "v0::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:430
#[test]
fn wp194_c_d8_nested_expansion_redefined() {
    pin(
        &Variant {
            class: "raw-c",
            name: "d8-nested-expansion-redefined",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define NS1 v1\n#define NSX NS1\nnamespace legacy::NSX {\ninline int m() { return 0; }\n#undef NS1\n#define NS1 v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#undef NS1\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:450
#[test]
fn wp194_c_d5_redefined_in_one_view() {
    pin(
        &Variant {
            class: "raw-c",
            name: "d5-redefined-in-one-view",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define NS1 v1\nnamespace legacy::NS1 {\ninline int m() { return 0; }\n#ifdef B\n#undef NS1\n#define NS1 v2\n#endif\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n#undef NS1\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
                ("b.cpp", "#include \"a.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DB"]), ("b.cpp", &[])]),
            include: &["a.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f("legacy::v1::m()", "v1::m"),
                f("legacy::v1::m2()", "v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:468
#[test]
fn wp194_c_d5b_header_macro_differs_by_view_unchanged() {
    pin(
        &Variant {
            class: "raw-c",
            name: "d5b-header-macro-differs-by-view-unchanged",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#ifdef A\n#define VIS __attribute__((visibility(\"hidden\")))\n#else\n#define VIS\n#endif\nnamespace VIS legacy {\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
                ("b.cpp", "#include \"a.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["a.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:564
#[test]
fn wp194_c_f2_units_order_openings_differently() {
    pin_with_bound(
        &Variant {
            class: "raw-c",
            name: "f2-units-order-openings-differently",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "x.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "y.h",
                    "#pragma once\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
                ),
                (
                    "z.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int m3() { return 3; }\n} }\n",
                ),
                ("all.h", "#pragma once\n#include \"x.h\"\n#include \"z.h\"\n#include \"y.h\"\n"),
                ("a.cpp", "#include \"x.h\"\n#include \"y.h\"\n"),
                ("b.cpp", "#include \"z.h\"\n#include \"y.h\"\n#include \"x.h\"\n"),
            ],
            views: None,
            include: &["all.h"],
            checks: &[
                f("legacy::v1::s()", "s"),
                f("legacy::v1::m()", "m"),
                f("legacy::v1::m3()", "m3"),
            ],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:585
#[test]
fn wp194_c_f3_first_inline_opening_in_one_view() {
    pin_with_bound(
        &Variant {
            class: "raw-c",
            name: "f3-first-inline-opening-in-one-view",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy {\n#ifdef A\ninline namespace v1 { inline int s() { return 1; } }\n#endif\n}\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
                ("b.cpp", "#include \"b.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["b.h"],
            checks: &[
                f_if("legacy::v1::s()", "s", "A"),
                f_if("legacy::v1::m()", "m", "A"),
                f("legacy::v1::m()", "v1::m"),
            ],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:604
#[test]
fn wp194_c_f3b_inline_header_included_under_condition() {
    pin_with_bound(
        &Variant {
            class: "raw-c",
            name: "f3b-inline-header-included-under-condition",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "i.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 { inline int s() { return 1; } } }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#ifdef A\n#include \"i.h\"\n#endif\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n#ifndef A\nnamespace legacy { namespace v1 { inline int s() { return 3; } } }\n#endif\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
                ("b.cpp", "#include \"b.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["b.h"],
            checks: &[
                f("legacy::v1::s()", "v1::s"),
                f_if("legacy::v1::m()", "m", "A"),
                f("legacy::v1::m()", "v1::m"),
            ],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\n",
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:635
#[test]
fn wp194_c_k1_movers_in_member_include_crossing_stayer() {
    pin(
        &Variant {
            class: "raw-c",
            name: "k1-movers-in-member-include-crossing-stayer",
            policy: "stay legacy::s()\n",
            files: &[
                ("inner.h", "inline int m() { return 0; }\n"),
                (
                    "a.h",
                    "#pragma once\n#define PRE static_assert(true); inline int\nnamespace legacy {\n#include \"inner.h\"\nPRE s() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:648
// View B skips `#ifdef A` holding the plain inline function definition
// `inline int a() { return 0; }`. Kiln WP-5400 (Kiln -1883) certifies such arms,
// so H2 admits the cut after `#endif` without A6 and the row wraps in round 1
// (Kiln WP-5350's `DeclarationBraces` check refused that cut before it).
#[test]
fn wp194_c_k2_nested_hidden_groups() {
    pin(
        &Variant {
            class: "raw-c",
            name: "k2-nested-hidden-groups",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "h.h",
                    "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\n#ifdef A\ninline int a() { return 0; }\n#if 0\ninline int hidden() { return 0; }\n#endif\n#endif\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["h.h"],
            checks: &[
                f("legacy::s()", "s"),
                f("legacy::m()", "m"),
                f("legacy::m2()", "m2"),
                f_if("legacy::a()", "a", "A"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:669
#[test]
fn wp194_c_k3_parsed_group_without_member_residue() {
    pin(
        &Variant {
            class: "raw-c",
            name: "k3-parsed-group-without-member-residue",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "h.h",
                    "#pragma once\nnamespace legacy\n#define X 1\n{\n#ifdef A\nstatic_assert(true);\n#endif\ninline int s() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["h.h"],
            checks: &[f("legacy::s()", "s")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:710
#[test]
fn wp194_c_k5_conditional_split_one_observer() {
    pin(
        &Variant {
            class: "raw-c",
            name: "k5-conditional-split-one-observer",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "h.h",
                    "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\n#ifdef A\nstatic_assert(true); inline\n#endif\nint s() { return 0; }\ninline int m2() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["h.h"],
            checks: &[f("legacy::s()", "s"), f("legacy::m()", "m"), f("legacy::m2()", "m2")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:725
#[test]
fn wp194_c_k5b_conditional_split_one_observer_hidden_no_mover() {
    pin(
        &Variant {
            class: "raw-c",
            name: "k5b-conditional-split-one-observer-hidden-no-mover",
            policy: "stay legacy::s()\n",
            files: &[
                (
                    "h.h",
                    "#pragma once\nnamespace legacy {\n#if 0\ninline int hidden() { return 0; }\n#endif\n#ifdef A\nstatic_assert(true); inline\n#endif\nint s() { return 0; }\n}\n",
                ),
                ("a.cpp", "#include \"h.h\"\n"),
                ("b.cpp", "#include \"h.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["h.h"],
            checks: &[f("legacy::s()", "s")],
            pre_ill_formed: false,
        },
        None,
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:762
#[test]
fn wp194_c_dbg_f1b_r1() {
    pin_with_bound(
        &Variant {
            class: "raw-c",
            name: "dbg-f1b-r1",
            policy: "stay legacy::v1::s()\nstay legacy::v1::m()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#if 0\ninline\n#endif\nnamespace v1 {\ninline int m() { return 2; }\n} }\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\nstay legacy::v1::m\n",
    );
}

// crates/slip_refactor/tests/zz_review194c.rs:770
#[test]
fn wp194_c_dbg_f1b2_r1() {
    pin_with_bound(
        &Variant {
            class: "raw-c",
            name: "dbg-f1b2-r1",
            policy: "stay legacy::v1::s()\nstay legacy::v1::m()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#if 0\nint hidden;\n#endif\nnamespace v1 {\ninline int m() { return 2; }\n} }\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
        "stay legacy::v1::s\nstay legacy::v1::m\n",
    );
}
