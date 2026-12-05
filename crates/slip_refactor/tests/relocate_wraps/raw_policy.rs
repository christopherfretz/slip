//! Published explicit stay policies whose archived versions use bare names.

use super::{Variant, f, f_if, pin};

// 84ac5333e:crates/slip_refactor/tests/zz_review194.rs:399
#[test]
fn wp194_a_p23_owned_inline_first_stays() {
    pin(
        &Variant {
            class: "raw-a",
            name: "p23-owned-inline-first-stays",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            views: None,
            include: &[],
            checks: &[],
            pre_ill_formed: false,
        },
        None,
    );
}

// 4aaaf074e:crates/slip_refactor/tests/zz_review194b.rs:639
#[test]
fn wp194_b_q3c_f6_three_openings() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q3c-f6-three-openings",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\nnamespace legacy { inline int other() { return 3; } }\n",
                ),
                (
                    "c.h",
                    "#pragma once\n#include \"b.h\"\nnamespace legacy { namespace v1 {\ninline int m3() { return 2; }\n} }\n",
                ),
                ("a.cpp", "#include \"c.h\"\n"),
            ],
            views: None,
            include: &["c.h"],
            checks: &[
                f("legacy::v1::s()", "s"),
                f("legacy::v1::m()", "m"),
                f("legacy::v1::m3()", "m3"),
                f("legacy::other()", "other"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// 4aaaf074e:crates/slip_refactor/tests/zz_review194b.rs:660
#[test]
fn wp194_b_q3d_f6_mixed_inline_opening() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q3d-f6-mixed-inline-opening",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\ninline int a1() { return 1; }\ninline int a2() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            views: None,
            include: &["b.h"],
            checks: &[
                f("legacy::v1::s()", "s"),
                f("legacy::v1::a1()", "a1"),
                f("legacy::v1::a2()", "a2"),
                f("legacy::v1::m()", "m"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// 4aaaf074e:crates/slip_refactor/tests/zz_review194b.rs:710
#[test]
fn wp194_b_q3e_all_inline_split() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q3e-all-inline-split",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy { inline namespace v1 {\ninline int m() { return 2; }\n} }\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            views: None,
            include: &["b.h"],
            checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// 4aaaf074e:crates/slip_refactor/tests/zz_review194b.rs:726
#[test]
fn wp194_b_q3f_inline_opening_in_one_tu() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q3f-inline-opening-in-one-tu",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {} }\nnamespace legacy { namespace v1 {\ninline int m() { return 2; }\n} }\n",
                ),
                ("a.cpp", "#include \"a.h\"\n#include \"b.h\"\n"),
                ("b.cpp", "#include \"b.h\"\n"),
            ],
            views: None,
            include: &["a.h", "b.h"],
            checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// 4aaaf074e:crates/slip_refactor/tests/zz_review194b.rs:791
#[test]
fn wp194_b_q4c_header_macro_redefined_in_body() {
    pin(
        &Variant {
            class: "raw-b",
            name: "q4c-header-macro-redefined-in-body",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define SEP ::\nnamespace legacy SEP v1 {\n#undef SEP\n#define SEP\ninline int m() { return 0; }\ninline int s() { return 0; }\ninline int m2() { return 0; }\n}\n",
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

// 69a766848:crates/slip_refactor/tests/zz_review194c.rs:272
#[test]
fn wp194_c_d1_ident_becomes_macro_nested_form() {
    pin(
        &Variant {
            class: "raw-c",
            name: "d1-ident-becomes-macro-nested-form",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy::v1 {\ninline int m() { return 0; }\n#define v1 v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef v1\n}\n",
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

// 69a766848:crates/slip_refactor/tests/zz_review194c.rs:282
#[test]
fn wp194_c_d1b_ident_becomes_macro_nested_opening() {
    pin(
        &Variant {
            class: "raw-c",
            name: "d1b-ident-becomes-macro-nested-opening",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy {\nnamespace v1 {\ninline int m() { return 0; }\n#define v1 v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef v1\n}\n}\n",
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

// 69a766848:crates/slip_refactor/tests/zz_review194c.rs:293
#[test]
fn wp194_c_d2_arg_token_becomes_macro() {
    pin(
        &Variant {
            class: "raw-c",
            name: "d2-arg-token-becomes-macro",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define NM(x) x\nnamespace legacy::NM(v1) {\ninline int m() { return 0; }\n#define v1 v2\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef v1\n}\n",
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

// 69a766848:crates/slip_refactor/tests/zz_review194c.rs:493
#[test]
fn wp194_c_f1_directive_line_ends_in_inline() {
    pin(
        &Variant {
            class: "raw-c",
            name: "f1-directive-line-ends-in-inline",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#define FI inline\nnamespace v1 {\ninline int m() { return 2; }\n} }\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            views: None,
            include: &["b.h"],
            checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// 69a766848:crates/slip_refactor/tests/zz_review194c.rs:505
#[test]
fn wp194_c_f1b_skipped_group_holds_inline() {
    pin(
        &Variant {
            class: "raw-c",
            name: "f1b-skipped-group-holds-inline",
            policy: "stay legacy::v1::s()\n",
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
            include: &["b.h"],
            checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// 69a766848:crates/slip_refactor/tests/zz_review194c.rs:518
#[test]
fn wp194_c_f1c_readonly_first_directive_inline() {
    pin(
        &Variant {
            class: "raw-c",
            name: "f1c-readonly-first-directive-inline",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "dep/ro.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include <ro.h>\nnamespace legacy {\n#define FI inline\nnamespace v1 {\ninline int m() { return 2; }\n} }\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            views: None,
            include: &["b.h"],
            checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// 69a766848:crates/slip_refactor/tests/zz_review194c.rs:531
#[test]
fn wp194_c_f7_nested_form_macro_inline() {
    pin(
        &Variant {
            class: "raw-c",
            name: "f7-nested-form-macro-inline",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\n#define INL inline\nnamespace legacy::INL v1 {\ninline int m() { return 1; }\n}\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy::v1 {\ninline int s() { return 2; }\n}\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            views: None,
            include: &["b.h"],
            checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// 69a766848:crates/slip_refactor/tests/zz_review194c.rs:543
#[test]
fn wp194_c_f6_nested_form_inline_stays() {
    pin(
        &Variant {
            class: "raw-c",
            name: "f6-nested-form-inline-stays",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy::inline v1 {\ninline int s() { return 1; }\n}\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy::v1 {\ninline int m() { return 2; }\n}\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            views: None,
            include: &["b.h"],
            checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// 69a766848:crates/slip_refactor/tests/zz_review194c.rs:793
#[test]
fn wp194_c_h2_hidden_group_plain_reopening_of_inline_cure() {
    pin(
        &Variant {
            class: "raw-c",
            name: "h2-hidden-group-plain-reopening-of-inline-cure",
            policy: "stay legacy::v1::s()\n",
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
            include: &["b.h"],
            checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::m()", "m")],
            pre_ill_formed: false,
        },
        None,
    );
}

// 69a766848:crates/slip_refactor/tests/zz_review194c.rs:781
#[test]
fn wp194_c_h1_hidden_group_plain_reopening_of_inline_nothing_moves() {
    pin(
        &Variant {
            class: "raw-c",
            name: "h1-hidden-group-plain-reopening-of-inline-nothing-moves",
            policy: "stay legacy::v1::s()\nstay legacy::v1::t()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#if 0\nint hidden;\n#endif\nnamespace v1 {\ninline int t() { return 2; }\n} }\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            views: None,
            include: &["b.h"],
            checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::t()", "t")],
            pre_ill_formed: false,
        },
        None,
    );
}

// 69a766848:crates/slip_refactor/tests/zz_review194c.rs:806
#[test]
fn wp194_c_h3_hidden_group_root_mover_plain_reopening_stayer() {
    pin(
        &Variant {
            class: "raw-c",
            name: "h3-hidden-group-root-mover-plain-reopening-stayer",
            policy: "stay legacy::v1::s()\nstay legacy::v1::t()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy {\n#if 0\nint hidden;\n#endif\ninline int x() { return 3; }\nnamespace v1 {\ninline int t() { return 2; }\n} }\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            views: None,
            include: &["b.h"],
            checks: &[f("legacy::v1::s()", "s"), f("legacy::v1::t()", "t"), f("legacy::x()", "x")],
            pre_ill_formed: false,
        },
        None,
    );
}

// 69a766848:crates/slip_refactor/tests/zz_review194c.rs:818
#[test]
fn wp194_c_h4_hidden_group_plain_nothing_moves() {
    pin(
        &Variant {
            class: "raw-c",
            name: "h4-hidden-group-plain-nothing-moves",
            policy: "stay legacy::v1::t()\n",
            files: &[
                (
                    "b.h",
                    "#pragma once\nnamespace legacy {\n#if 0\nint hidden;\n#endif\nnamespace v1 {\ninline int t() { return 2; }\n} }\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
            ],
            views: None,
            include: &["b.h"],
            checks: &[f("legacy::v1::t()", "v1::t")],
            pre_ill_formed: false,
        },
        None,
    );
}

// a6b168eee:crates/slip_refactor/tests/zz_review194d.rs:609
#[test]
fn wp194_d_q2mb_middle_component_clang() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q2mb-middle-component-clang",
            policy: "stay legacy::mid::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy::mid::v1 {\ninline int m() { return 0; }\n#define mid zz\ninline int s() { return 0; }\ninline int m2() { return 0; }\n#undef mid\n}\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[
                f("legacy::mid::v1::s()", "mid::v1::s"),
                f("legacy::mid::v1::m()", "mid::v1::m"),
                f("legacy::mid::v1::m2()", "mid::v1::m2"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// a6b168eee:crates/slip_refactor/tests/zz_review194d.rs:532
#[test]
fn wp194_d_q4d2_plain_reopening_only_mover_in_one_observer() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q4d2-plain-reopening-only-mover-in-one-observer",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
                ("b.cpp", "#include \"b.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["b.h"],
            checks: &[f("legacy::v1::s()", "s"), f_if("legacy::v1::m()", "m", "A")],
            pre_ill_formed: false,
        },
        None,
    );
}

// a6b168eee:crates/slip_refactor/tests/zz_review194d.rs:590
#[test]
fn wp194_d_q7_q4d2_user_action_applied() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q7-q4d2-user-action-applied",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\n} }\n",
                ),
                (
                    "b.h",
                    "#pragma once\n#include \"a.h\"\nnamespace legacy { inline namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n",
                ),
                ("a.cpp", "#include \"b.h\"\n"),
                ("b.cpp", "#include \"b.h\"\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["b.h"],
            checks: &[f("legacy::v1::s()", "s"), f_if("legacy::v1::m()", "m", "A")],
            pre_ill_formed: false,
        },
        None,
    );
}

// a6b168eee:crates/slip_refactor/tests/zz_review194d.rs:633
#[test]
fn wp194_d_q4g_culprit_only_in_moverless_observer() {
    pin(
        &Variant {
            class: "raw-d",
            name: "q4g-culprit-only-in-moverless-observer",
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
                    "b.h",
                    "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n} }\n",
                ),
                (
                    "dep/d.h",
                    "#pragma once\nnamespace acme { inline namespace v1 { inline int d() { return 4; } } }\n",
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
    );
}

// 484806d6d:crates/slip_refactor/tests/zz_review194e.rs:351
#[test]
fn wp194_e_e6_local_root_mover_pinned_first() {
    pin(
        &Variant {
            class: "raw-e",
            name: "e6-local-root-mover-pinned-first",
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
                f("legacy::x()", "x"),
                f_if("legacy::v1::m()", "v1::m", "A"),
                f("legacy::v1::m3()", "v1::m3"),
                f("legacy::v1::s()", "v1::s"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// 484806d6d:crates/slip_refactor/tests/zz_review194e.rs:361
#[test]
fn wp194_e_e9_culprit_local_movers_partial() {
    pin(
        &Variant {
            class: "raw-e",
            name: "e9-culprit-local-movers-partial",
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
                    "#pragma once\nnamespace legacy { namespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#else\ninline int n() { return 5; }\n#endif\n} }\n",
                ),
                (
                    "chk.h",
                    "#include \"a.h\"\n#ifndef A\n#include \"c.h\"\n#endif\n#include \"b.h\"\n#include <d.h>\n#ifdef A\n#include \"c.h\"\n#endif\n",
                ),
                ("a.cpp", "#include \"a.h\"\n#include \"b.h\"\n#include <d.h>\n#include \"c.h\"\n"),
                ("b.cpp", "#include \"a.h\"\n#include \"c.h\"\n#include \"b.h\"\n#include <d.h>\n"),
            ],
            views: Some(&[("a.cpp", &["-DA"]), ("b.cpp", &[])]),
            include: &["chk.h"],
            checks: &[
                f("legacy::v1::s()", "s"),
                f_if("legacy::v1::m()", "m", "A"),
                f_if("legacy::v1::n()", "n", "NOTA"),
                f("legacy::v1::m3()", "m3"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// 484806d6d:crates/slip_refactor/tests/zz_review194e.rs:484
#[test]
fn wp194_e_e12_root_movers_split_across_observers() {
    pin(
        &Variant {
            class: "raw-e",
            name: "e12-root-movers-split-across-observers",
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
                    "#pragma once\nnamespace legacy {\n#ifdef A\ninline int x() { return 7; }\n#else\ninline int y() { return 8; }\n#endif\nnamespace v1 {\n#ifdef A\ninline int m() { return 2; }\n#endif\n}\n}\n",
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
                f_if("legacy::x()", "x", "A"),
                f_if("legacy::v1::m()", "v1::m", "A"),
                f("legacy::v1::m3()", "v1::m3"),
            ],
            pre_ill_formed: false,
        },
        None,
    );
}

// 484806d6d:crates/slip_refactor/tests/zz_review194e.rs:510
#[test]
fn wp194_e_e13c_digraph_nested_stayer_last() {
    pin(
        &Variant {
            class: "raw-e",
            name: "e13c-digraph-nested-stayer-last",
            policy: "stay legacy::v1::s()\n",
            files: &[
                (
                    "a.h",
                    "#pragma once\nnamespace legacy <% namespace v1 <%\ninline int m() { return 0; }\ninline int s() { return 0; }\n%> %>\n",
                ),
                ("a.cpp", "#include \"a.h\"\n"),
            ],
            views: None,
            include: &["a.h"],
            checks: &[f("legacy::v1::s()", "v1::s"), f("legacy::v1::m()", "v1::m")],
            pre_ill_formed: false,
        },
        None,
    );
}
